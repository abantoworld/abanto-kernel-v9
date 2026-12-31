// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Hardware HAL — Freestanding Serial, ELF Slot Probe & QEMU Poweroff)
// Environment: #![no_std], zero alloc

//! Freestanding hardware bring-up routines for real / QEMU execution across
//! `x86_64`, `AArch64`, and `RISC-V 64`.
//!
//! Host `cargo test` executes the pure slice parser [`scan_loaded_elf_envelope`]
//! while privileged I/O (`COM1`, `PL011`, `NS16550A`, `PSCI`, `OpenSBI SRST`,
//! physical guest-RAM slot inspection) is gated strictly to `#[cfg(target_os = "none")]`.

use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoEnvelope8, Aep8SandboxManifest, AEP8_SANDBOX_SIZE_BYTES,
    ENVELOPE8_FORMAT_VERSION, ENVELOPE8_SIZE_BYTES,
};

/// ELF64 header byte size.
const ELF64_HEADER_BYTES: usize = 64;

/// Maximum guest RAM span scanned per `-device loader` binary slot (512 KiB).
pub const MAX_LOADED_SLOT_SCAN_BYTES: usize = 512 * 1024;

/// Decoded ELF64 + 32-byte [`AbantoEnvelope8`] payload discovered inside a byte window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedElfEnvelope {
    /// Decoded 32-byte envelope header.
    pub envelope: AbantoEnvelope8,
    /// Exact little-endian wire bytes of the discovered [`AbantoEnvelope8`].
    pub envelope_bytes: [u8; ENVELOPE8_SIZE_BYTES],
    /// Byte offset inside the scanned image buffer where the envelope was found.
    pub envelope_offset: usize,
    /// Optional 32-byte [`Aep8SandboxManifest`] stored directly after an `AEP8` envelope.
    pub aep8_manifest: Option<Aep8SandboxManifest>,
}

/// Validates an ELF64 little-endian header matching `expected_machine` and locates
/// its embedded 32-byte [`AbantoEnvelope8`] matching `expected_kind`.
pub fn scan_loaded_elf_envelope(
    image: &[u8],
    expected_machine: u16,
    expected_kind: AbantoArtifact8Kind,
) -> Option<LoadedElfEnvelope> {
    if image.len() < ELF64_HEADER_BYTES + ENVELOPE8_SIZE_BYTES {
        return None;
    }
    if image[0] != 0x7F || image[1] != b'E' || image[2] != b'L' || image[3] != b'F' {
        return None;
    }
    if image[4] != 2 || image[5] != 1 {
        return None;
    }
    let e_machine = u16::from_le_bytes([image[18], image[19]]);
    if e_machine != expected_machine {
        return None;
    }

    let magic = expected_kind.magic();
    let ver_le = ENVELOPE8_FORMAT_VERSION.to_le_bytes();
    let scan_end = image.len() - ENVELOPE8_SIZE_BYTES;
    let mut off = 64usize;
    while off <= scan_end {
        if image[off] == magic[0]
            && image[off + 1] == magic[1]
            && image[off + 2] == magic[2]
            && image[off + 3] == magic[3]
            && image[off + 4] == ver_le[0]
            && image[off + 5] == ver_le[1]
        {
            let mut raw = [0u8; ENVELOPE8_SIZE_BYTES];
            let mut idx = 0usize;
            while idx < ENVELOPE8_SIZE_BYTES {
                raw[idx] = image[off + idx];
                idx += 1;
            }
            let env = AbantoEnvelope8::from_le_bytes(raw);
            let min_img = (env.seal_offset as u64).saturating_add(env.seal_bytes as u64);
            if env.validate(min_img).ok() == Some(expected_kind) {
                let aep8_manifest = if matches!(expected_kind, AbantoArtifact8Kind::PackageAep8)
                    && off + ENVELOPE8_SIZE_BYTES + AEP8_SANDBOX_SIZE_BYTES <= image.len()
                {
                    let mut mraw = [0u8; AEP8_SANDBOX_SIZE_BYTES];
                    let mut midx = 0usize;
                    while midx < AEP8_SANDBOX_SIZE_BYTES {
                        mraw[midx] = image[off + ENVELOPE8_SIZE_BYTES + midx];
                        midx += 1;
                    }
                    let manifest = Aep8SandboxManifest::from_le_bytes(mraw);
                    if manifest.validate().is_ok() {
                        Some(manifest)
                    } else {
                        return None;
                    }
                } else {
                    None
                };

                return Some(LoadedElfEnvelope {
                    envelope: env,
                    envelope_bytes: raw,
                    envelope_offset: off,
                    aep8_manifest,
                });
            }
        }
        off += 8;
    }
    None
}

#[cfg(target_os = "none")]
mod hw {
    use core::arch::asm;

    use abanto_ipc_protocol::{
        AbantoConsoleMailbox, AbantoOsConsoleEntry, AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ,
        ABANTO_SHMEM_FLAG_WRITE, FLAG_BORROWED,
    };
    use abanto_kernel_abi::{
        AbantoArtifact8Kind, AbantoBootDescriptor, AbantoBootMode, AbantoCapRights,
        AbantoEnvelope8, ABANTO_BOOT_MAGIC, ABANTO_KERNEL_ABI_MINOR, ENV8_FLAG_HEADLESS_OK,
        ENV8_FLAG_ISOLATED_PIE,
    };
    #[cfg(target_arch = "aarch64")]
    use abanto_kernel_abi::ENV8_ARCH_AARCH64;
    #[cfg(target_arch = "riscv64")]
    use abanto_kernel_abi::ENV8_ARCH_RISCV64;
    #[cfg(target_arch = "x86_64")]
    use abanto_kernel_abi::ENV8_ARCH_X86_64;

    use crate::arch::ACTIVE_ARCH;
    use crate::boot::verify_three_binary_launch;
    use crate::hal::baremetal::{
        scan_loaded_elf_envelope, LoadedElfEnvelope, MAX_LOADED_SLOT_SCAN_BYTES,
    };
    use crate::hal::PageGranule;
    use crate::kernel_core::domain::DomainId;
    use crate::kernel_core::ipc::empty_envelope;
    use crate::kernel_core::isolation_runtime::IsolationRuntime;

    struct ArchHardwareSlots {
        elf_machine: u16,
        arch_mask: u16,
        arch_id: u16,
        root_tag: &'static str,
        kernel_root_phys: u64,
        aos_slot_phys: u64,
        aos_runtime_base: u64,
        aos_runtime_end: u64,
        aui_slot_phys: u64,
        aep_slot_phys: u64,
        root_os_phys: u64,
        root_gui_phys: u64,
        root_app_phys: u64,
        mmio_gpu_phys: u64,
        mmio_input_phys: u64,
    }

    #[cfg(target_arch = "x86_64")]
    const HW_SLOTS: ArchHardwareSlots = ArchHardwareSlots {
        elf_machine: 0x003E,
        arch_mask: ENV8_ARCH_X86_64,
        arch_id: 1,
        root_tag: "CR3",
        kernel_root_phys: 0x0010_2000,
        aos_slot_phys: 0x0200_0000,
        aos_runtime_base: 0x0220_0000,
        aos_runtime_end: 0x0240_0000,
        aui_slot_phys: 0x0240_0000,
        aep_slot_phys: 0x0280_0000,
        root_os_phys: 0x0060_0000,
        root_gui_phys: 0x0070_0000,
        root_app_phys: 0x0080_0000,
        mmio_gpu_phys: 0xFE00_0000,
        mmio_input_phys: 0xFE01_0000,
    };

    #[cfg(target_arch = "aarch64")]
    const HW_SLOTS: ArchHardwareSlots = ArchHardwareSlots {
        elf_machine: 0x00B7,
        arch_mask: ENV8_ARCH_AARCH64,
        arch_id: 2,
        root_tag: "TTBR0",
        kernel_root_phys: 0x4008_1000,
        aos_slot_phys: 0x4200_0000,
        aos_runtime_base: 0x4220_0000,
        aos_runtime_end: 0x4240_0000,
        aui_slot_phys: 0x4240_0000,
        aep_slot_phys: 0x4280_0000,
        root_os_phys: 0x4060_0000,
        root_gui_phys: 0x4070_0000,
        root_app_phys: 0x4080_0000,
        mmio_gpu_phys: 0x0A00_0000,
        mmio_input_phys: 0x0A00_1000,
    };

    #[cfg(target_arch = "riscv64")]
    const HW_SLOTS: ArchHardwareSlots = ArchHardwareSlots {
        elf_machine: 0x00F3,
        arch_mask: ENV8_ARCH_RISCV64,
        arch_id: 3,
        root_tag: "satp",
        kernel_root_phys: 0x8020_1000,
        aos_slot_phys: 0x8200_0000,
        aos_runtime_base: 0x8220_0000,
        aos_runtime_end: 0x8240_0000,
        aui_slot_phys: 0x8240_0000,
        aep_slot_phys: 0x8280_0000,
        root_os_phys: 0x8060_0000,
        root_gui_phys: 0x8070_0000,
        root_app_phys: 0x8080_0000,
        mmio_gpu_phys: 0x1000_1000,
        mmio_input_phys: 0x1000_2000,
    };

    struct StaticRuntimeCell(core::cell::UnsafeCell<IsolationRuntime>);
    // SAFETY: Early bare-metal bring-up executes strictly single-core prior to SMP secondary wakeup.
    unsafe impl Sync for StaticRuntimeCell {}

    struct StaticMailboxCell(core::cell::UnsafeCell<AbantoConsoleMailbox>);
    // SAFETY: Single-core console pump holds exclusive access to the static zero-copy mailbox.
    unsafe impl Sync for StaticMailboxCell {}

    static RT_PHASE_A: StaticRuntimeCell = StaticRuntimeCell(core::cell::UnsafeCell::new(
        IsolationRuntime::new(ACTIVE_ARCH.arch_id, PageGranule::K4, HW_SLOTS.kernel_root_phys),
    ));
    static RT_PHASE_B: StaticRuntimeCell = StaticRuntimeCell(core::cell::UnsafeCell::new(
        IsolationRuntime::new(ACTIVE_ARCH.arch_id, PageGranule::K4, HW_SLOTS.kernel_root_phys),
    ));
    static CONSOLE_MAILBOX: StaticMailboxCell = StaticMailboxCell(core::cell::UnsafeCell::new(
        AbantoConsoleMailbox::new(
            HW_SLOTS.arch_id,
            HW_SLOTS.kernel_root_phys,
            0,
            0,
            0,
            1,
            AbantoSharedWindow {
                region_handle: 1,
                byte_len: 4096,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE | FLAG_BORROWED,
                reserved: 0,
            },
        ),
    ));

    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn port_in_u8(port: u16) -> u8 {
        let val: u8;
        // SAFETY: Ring-0 early boot UART status poll on COM1 I/O port.
        unsafe {
            asm!("in al, dx", in("dx") port, out("al") val, options(nomem, nostack, preserves_flags));
        }
        val
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn port_out_u8(port: u16, val: u8) {
        // SAFETY: Ring-0 early boot write to COM1 UART or QEMU debug-exit port.
        unsafe {
            asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn port_out_u16(port: u16, val: u16) {
        // SAFETY: Ring-0 ACPI PM shutdown write to QEMU i440FX/Q35 port.
        unsafe {
            asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack, preserves_flags));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn port_out_u32(port: u16, val: u32) {
        // SAFETY: Ring-0 PCI configuration address latch write (0xCF8).
        unsafe {
            asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn port_in_u32(port: u16) -> u32 {
        let val: u32;
        // SAFETY: Ring-0 PCI configuration data read (0xCFC).
        unsafe {
            asm!("in eax, dx", in("dx") port, out("eax") val, options(nomem, nostack, preserves_flags));
        }
        val
    }

    #[cfg(target_arch = "x86_64")]
    fn pci_cfg_read_u32(bus: u8, dev: u8, func: u8, reg: u8) -> u32 {
        let addr = 0x8000_0000u32
            | ((bus as u32) << 16)
            | ((dev as u32) << 11)
            | ((func as u32) << 8)
            | ((reg as u32) & 0xFC);
        port_out_u32(0xCF8, addr);
        port_in_u32(0xCFC)
    }

    #[cfg(target_arch = "riscv64")]
    fn pci_cfg_read_u32(bus: u8, dev: u8, func: u8, reg: u8) -> u32 {
        // QEMU virt PCIe ECAM aperture (identity-mapped inside 0x0000_0000..0x4000_0000).
        let addr = 0x3000_0000usize
            + ((bus as usize) << 20)
            + ((dev as usize) << 15)
            + ((func as usize) << 12)
            + ((reg as usize) & 0xFFC);
        // SAFETY: Identity-mapped QEMU virt PCIe ECAM region.
        unsafe { core::ptr::read_volatile(addr as *const u32) }
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "riscv64"))]
    fn classify_pci_tag(class_code: u8, subclass: u8, prog_if: u8) -> &'static str {
        match (class_code, subclass, prog_if) {
            (0x01, 0x08, _) => "nvme",
            (0x01, 0x06, _) => "sata",
            (0x02, _, _) => "net",
            (0x03, _, _) => "gpu",
            (0x04, 0x03, _) => "audio",
            (0x0C, 0x03, 0x30) => "xhci",
            (0x0C, 0x03, _) => "usb",
            _ => "pci",
        }
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "riscv64"))]
    fn uart_write_hex_byte(b: u8) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        uart_write_byte(HEX[(b >> 4) as usize]);
        uart_write_byte(HEX[(b & 0xF) as usize]);
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "riscv64"))]
    fn uart_write_hex_u16(v: u16) {
        uart_write_hex_byte((v >> 8) as u8);
        uart_write_hex_byte((v & 0xFF) as u8);
    }

    fn scan_platform_devices(primary_arg: u64) {
        #[cfg(any(target_arch = "x86_64", target_arch = "riscv64"))]
        {
            let _ = primary_arg;
            let mut found = 0u64;
            let mut dev = 0u8;
            while dev < 32 {
                let id0 = pci_cfg_read_u32(0, dev, 0, 0x00);
                let vendor0 = (id0 & 0xFFFF) as u16;
                if vendor0 != 0xFFFF && vendor0 != 0x0000 {
                    let hdr = ((pci_cfg_read_u32(0, dev, 0, 0x0C) >> 16) & 0xFF) as u8;
                    let max_func = if (hdr & 0x80) != 0 { 8u8 } else { 1u8 };
                    let mut func = 0u8;
                    while func < max_func {
                        let id = pci_cfg_read_u32(0, dev, func, 0x00);
                        let vendor = (id & 0xFFFF) as u16;
                        if vendor != 0xFFFF && vendor != 0x0000 {
                            let device = ((id >> 16) & 0xFFFF) as u16;
                            let class_reg = pci_cfg_read_u32(0, dev, func, 0x08);
                            let class_code = ((class_reg >> 24) & 0xFF) as u8;
                            let subclass = ((class_reg >> 16) & 0xFF) as u8;
                            let prog_if = ((class_reg >> 8) & 0xFF) as u8;
                            uart_write_str("[ABANTO-PCI] dev=00:");
                            uart_write_hex_byte(dev);
                            uart_write_byte(b'.');
                            uart_write_u64_dec(func as u64);
                            uart_write_str(" id=");
                            uart_write_hex_u16(vendor);
                            uart_write_byte(b':');
                            uart_write_hex_u16(device);
                            uart_write_str(" class=");
                            uart_write_hex_byte(class_code);
                            uart_write_byte(b':');
                            uart_write_hex_byte(subclass);
                            uart_write_str(" tag=");
                            uart_write_str(classify_pci_tag(class_code, subclass, prog_if));
                            uart_write_str("\n");
                            found += 1;
                        }
                        func += 1;
                    }
                }
                dev += 1;
            }
            uart_write_str("[ABANTO-PCI] discovered=");
            uart_write_u64_dec(found);
            uart_write_str("\n");
        }
        #[cfg(target_arch = "aarch64")]
        {
            let mut fdt_ok = false;
            if (0x4000_0000..0x7F00_0000).contains(&primary_arg) && (primary_arg & 3) == 0 {
                // SAFETY: Bounded inside identity-mapped QEMU virt Normal RAM range.
                let magic_be = unsafe { core::ptr::read_volatile(primary_arg as usize as *const u32) };
                if u32::from_be(magic_be) == 0xD00D_FEED {
                    fdt_ok = true;
                }
            }
            uart_write_str("[ABANTO-PCI] discovered=0 bus=");
            if fdt_ok {
                uart_write_str("fdt-ready\n");
            } else {
                uart_write_str("uefi-platform\n");
            }
        }
    }

    fn probe_boot_framebuffer(primary_arg: u64) {
        let in_ram = {
            #[cfg(target_arch = "x86_64")]
            {
                (0x0000_1000..0x3F00_0000).contains(&primary_arg)
            }
            #[cfg(target_arch = "aarch64")]
            {
                (0x4000_0000..0x7F00_0000).contains(&primary_arg)
            }
            #[cfg(target_arch = "riscv64")]
            {
                (0x8000_0000..0xBF00_0000).contains(&primary_arg)
            }
        };
        if in_ram && (primary_arg & 7) == 0 {
            // SAFETY: Alignment and RAM window verified before probing magic field.
            let magic = unsafe { core::ptr::read_volatile(primary_arg as usize as *const u64) };
            if magic == ABANTO_BOOT_MAGIC {
                // SAFETY: Verified ABANTO_BOOT_MAGIC header at aligned physical address.
                let desc = unsafe {
                    core::ptr::read_volatile(primary_arg as usize as *const AbantoBootDescriptor)
                };
                if desc.framebuffer_phys != 0 && desc.framebuffer_dims != 0 {
                    let w = desc.framebuffer_dims >> 32;
                    let h = desc.framebuffer_dims & 0xFFFF_FFFF;
                    uart_write_str("[ABANTO-FB] base=");
                    uart_write_u64_hex(desc.framebuffer_phys);
                    uart_write_str(" dims=");
                    uart_write_u64_dec(w);
                    uart_write_byte(b'x');
                    uart_write_u64_dec(h);
                    uart_write_str("\n");
                    return;
                }
            }
        }
        uart_write_str("[ABANTO-FB] headless\n");
    }

    #[cfg(target_arch = "x86_64")]
    fn uart_init() {
        port_out_u8(0x3F8 + 1, 0x00);
        port_out_u8(0x3F8 + 3, 0x80);
        port_out_u8(0x3F8, 0x01);
        port_out_u8(0x3F8 + 1, 0x00);
        port_out_u8(0x3F8 + 3, 0x03);
        port_out_u8(0x3F8 + 2, 0xC7);
        port_out_u8(0x3F8 + 4, 0x0B);
    }

    #[cfg(target_arch = "x86_64")]
    fn uart_write_byte(byte: u8) {
        let mut spins = 0u32;
        while (port_in_u8(0x3FD) & 0x20) == 0 && spins < 100_000 {
            spins += 1;
        }
        port_out_u8(0x3F8, byte);
    }

    #[cfg(target_arch = "x86_64")]
    fn uart_try_read_byte() -> Option<u8> {
        if (port_in_u8(0x3FD) & 0x01) != 0 {
            Some(port_in_u8(0x3F8))
        } else {
            None
        }
    }

    #[cfg(target_arch = "aarch64")]
    fn uart_init() {}

    #[cfg(target_arch = "aarch64")]
    fn uart_write_byte(byte: u8) {
        const PL011_DR: *mut u32 = 0x0900_0000usize as *mut u32;
        const PL011_FR: *const u32 = 0x0900_0018usize as *const u32;
        let mut spins = 0u32;
        loop {
            // SAFETY: Identity-mapped QEMU virt PL011 Flag Register (Device-nGnRE).
            let fr = unsafe { core::ptr::read_volatile(PL011_FR) };
            if (fr & (1 << 5)) == 0 || spins >= 100_000 {
                break;
            }
            spins += 1;
        }
        // SAFETY: Identity-mapped QEMU virt PL011 Data Register.
        unsafe {
            core::ptr::write_volatile(PL011_DR, byte as u32);
        }
    }

    #[cfg(target_arch = "aarch64")]
    fn uart_try_read_byte() -> Option<u8> {
        const PL011_DR: *const u32 = 0x0900_0000usize as *const u32;
        const PL011_FR: *const u32 = 0x0900_0018usize as *const u32;
        // SAFETY: Identity-mapped QEMU virt PL011 Flag Register (RXFE = bit 4).
        let fr = unsafe { core::ptr::read_volatile(PL011_FR) };
        if (fr & (1 << 4)) == 0 {
            // SAFETY: RX FIFO non-empty; read oldest byte from PL011 Data Register.
            let val = unsafe { core::ptr::read_volatile(PL011_DR) };
            Some((val & 0xFF) as u8)
        } else {
            None
        }
    }

    #[cfg(target_arch = "riscv64")]
    fn uart_init() {}

    #[cfg(target_arch = "riscv64")]
    fn uart_write_byte(byte: u8) {
        const UART_THR: *mut u8 = 0x1000_0000usize as *mut u8;
        const UART_LSR: *const u8 = 0x1000_0005usize as *const u8;
        let mut spins = 0u32;
        loop {
            // SAFETY: Sv39 identity-mapped QEMU virt NS16550A Line Status Register.
            let lsr = unsafe { core::ptr::read_volatile(UART_LSR) };
            if (lsr & 0x20) != 0 || spins >= 100_000 {
                break;
            }
            spins += 1;
        }
        // SAFETY: Sv39 identity-mapped QEMU virt NS16550A Transmitter Holding Register.
        unsafe {
            core::ptr::write_volatile(UART_THR, byte);
        }
    }

    #[cfg(target_arch = "riscv64")]
    fn uart_try_read_byte() -> Option<u8> {
        const UART_RBR: *const u8 = 0x1000_0000usize as *const u8;
        const UART_LSR: *const u8 = 0x1000_0005usize as *const u8;
        // SAFETY: Sv39 identity-mapped QEMU virt NS16550A Line Status Register (DR = bit 0).
        let lsr = unsafe { core::ptr::read_volatile(UART_LSR) };
        if (lsr & 0x01) != 0 {
            // SAFETY: RX data ready; read byte from NS16550A Receive Buffer Register.
            Some(unsafe { core::ptr::read_volatile(UART_RBR) })
        } else {
            None
        }
    }

    fn uart_write_str(s: &str) {
        for &b in s.as_bytes() {
            if b == b'\n' {
                uart_write_byte(b'\r');
            }
            uart_write_byte(b);
        }
    }

    fn uart_write_u64_dec(mut n: u64) {
        let mut buf = [0u8; 20];
        if n == 0 {
            uart_write_byte(b'0');
            return;
        }
        let mut idx = 0usize;
        while n > 0 {
            buf[idx] = b'0' + (n % 10) as u8;
            n /= 10;
            idx += 1;
        }
        while idx > 0 {
            idx -= 1;
            uart_write_byte(buf[idx]);
        }
    }

    fn uart_write_u64_hex(n: u64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        uart_write_str("0x");
        let mut started = false;
        let mut shift = 60i32;
        while shift >= 0 {
            let nibble = ((n >> shift) & 0xF) as usize;
            if nibble != 0 || started || shift == 0 {
                started = true;
                uart_write_byte(HEX[nibble]);
            }
            shift -= 4;
        }
    }

    fn probe_guest_slot(
        slot_phys: u64,
        expected_machine: u16,
        expected_kind: AbantoArtifact8Kind,
    ) -> Option<LoadedElfEnvelope> {
        let ptr = slot_phys as usize as *const u8;
        // SAFETY: Identity-mapped guest RAM slot populated before boot by QEMU `-device loader`.
        let slice = unsafe { core::slice::from_raw_parts(ptr, MAX_LOADED_SLOT_SCAN_BYTES) };
        scan_loaded_elf_envelope(slice, expected_machine, expected_kind)
    }

    #[inline]
    fn read_le_u16(buf: &[u8], off: usize) -> Option<u16> {
        let end = off.checked_add(2)?;
        if end > buf.len() {
            return None;
        }
        Some(u16::from_le_bytes([buf[off], buf[off + 1]]))
    }

    #[inline]
    fn read_le_u32(buf: &[u8], off: usize) -> Option<u32> {
        let end = off.checked_add(4)?;
        if end > buf.len() {
            return None;
        }
        Some(u32::from_le_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
        ]))
    }

    #[inline]
    fn read_le_u64(buf: &[u8], off: usize) -> Option<u64> {
        let end = off.checked_add(8)?;
        if end > buf.len() {
            return None;
        }
        Some(u64::from_le_bytes([
            buf[off],
            buf[off + 1],
            buf[off + 2],
            buf[off + 3],
            buf[off + 4],
            buf[off + 5],
            buf[off + 6],
            buf[off + 7],
        ]))
    }

    /// Loads `abanto-os.aos` `PT_LOAD` segments into its isolated identity-mapped window
    /// `[runtime_base, runtime_end)` and locates its exported `ACLI` console poll entry.
    fn load_ring3_os_console_entry(
        slot_phys: u64,
        expected_machine: u16,
        runtime_base: u64,
        runtime_end: u64,
    ) -> Option<AbantoOsConsoleEntry> {
        let src_ptr = slot_phys as usize as *const u8;
        // SAFETY: Identity-mapped guest RAM slot populated by QEMU or UEFI loader.
        let image = unsafe { core::slice::from_raw_parts(src_ptr, MAX_LOADED_SLOT_SCAN_BYTES) };
        if image.len() < 64
            || image[0] != 0x7F
            || image[1] != b'E'
            || image[2] != b'L'
            || image[3] != b'F'
            || image[4] != 2
            || image[5] != 1
        {
            return None;
        }
        if read_le_u16(image, 18)? != expected_machine {
            return None;
        }
        let phoff = read_le_u64(image, 32)? as usize;
        let phentsize = read_le_u16(image, 54)? as usize;
        let phnum = read_le_u16(image, 56)? as usize;
        if phentsize < 56 || phnum == 0 || phnum > 32 {
            return None;
        }

        let mut exec_start = 0u64;
        let mut exec_end = 0u64;
        let mut ro_start = 0u64;
        let mut ro_end = 0u64;

        let mut idx = 0usize;
        while idx < phnum {
            let off = phoff.checked_add(idx.checked_mul(phentsize)?)?;
            let p_type = read_le_u32(image, off)?;
            if p_type == 1 {
                let p_flags = read_le_u32(image, off + 4)?;
                let p_offset = read_le_u64(image, off + 8)? as usize;
                let p_paddr = read_le_u64(image, off + 24)?;
                let p_filesz = read_le_u64(image, off + 32)? as usize;
                let p_memsz = read_le_u64(image, off + 40)?;
                let seg_end = p_paddr.checked_add(p_memsz)?;
                let file_end = p_offset.checked_add(p_filesz)?;
                if p_paddr < runtime_base || seg_end > runtime_end || file_end > image.len() {
                    return None;
                }
                if (p_filesz as u64) > p_memsz {
                    return None;
                }

                // Explicit byte placement loop into the dedicated runtime window (zero library copy call).
                let dst = p_paddr as usize as *mut u8;
                let mut bi = 0usize;
                while bi < p_filesz {
                    // SAFETY: Bounds checked strictly inside [runtime_base, runtime_end).
                    unsafe {
                        core::ptr::write_volatile(dst.add(bi), image[p_offset + bi]);
                    }
                    bi += 1;
                }
                let mut zi = p_filesz as u64;
                while zi < p_memsz {
                    // SAFETY: Zero-fills .bss tail inside [runtime_base, runtime_end).
                    unsafe {
                        core::ptr::write_volatile(dst.add(zi as usize), 0);
                    }
                    zi += 1;
                }

                if (p_flags & 1) != 0 {
                    exec_start = p_paddr;
                    exec_end = seg_end;
                } else if (p_flags & 2) == 0 && ro_start == 0 {
                    ro_start = p_paddr;
                    ro_end = seg_end;
                }
            }
            idx += 1;
        }

        if exec_start == 0 || exec_end <= exec_start || ro_start == 0 || ro_end <= ro_start {
            return None;
        }

        // Synchronize instruction cache after placing ELF PT_LOAD segments.
        #[cfg(target_arch = "aarch64")]
        // SAFETY: Ensures newly placed Ring-3 instructions are coherent before branch.
        unsafe {
            asm!("dsb ish", "ic iallu", "dsb ish", "isb", options(nomem, nostack));
        }
        #[cfg(target_arch = "riscv64")]
        // SAFETY: Ensures Sv39 instruction fetch observes newly placed Ring-3 text.
        unsafe {
            asm!("fence.i", options(nomem, nostack));
        }

        let ro_len = (ro_end - ro_start) as usize;
        // SAFETY: Validated non-zero read-only segment mapped inside identity RAM.
        let ro_slice = unsafe { core::slice::from_raw_parts(ro_start as usize as *const u8, ro_len) };
        let mut scan = 0usize;
        while scan + 16 <= ro_slice.len() {
            if ro_slice[scan] == b'A'
                && ro_slice[scan + 1] == b'C'
                && ro_slice[scan + 2] == b'L'
                && ro_slice[scan + 3] == b'I'
            {
                let ver = read_le_u32(ro_slice, scan + 4)?;
                let entry_addr = read_le_u64(ro_slice, scan + 8)?;
                if ver == 1 && entry_addr >= exec_start && entry_addr < exec_end {
                    // SAFETY: Verified address lies within loaded PF_X segment with matching ABI.
                    let func: AbantoOsConsoleEntry =
                        unsafe { core::mem::transmute::<usize, AbantoOsConsoleEntry>(entry_addr as usize) };
                    return Some(func);
                }
            }
            scan += 8;
        }
        None
    }

    fn build_128b_image(env_bytes: [u8; 32]) -> [u8; 128] {
        let mut img = [0u8; 128];
        img[..32].copy_from_slice(&env_bytes);
        img
    }

    fn make_adm8_image(arch_mask: u16) -> [u8; 128] {
        let env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::DriverAdm8,
            arch_mask,
            ENV8_FLAG_ISOLATED_PIE,
            ABANTO_KERNEL_ABI_MINOR,
            64,
            96,
            32,
        );
        build_128b_image(env.to_le_bytes())
    }

    fn arch_power_off() -> ! {
        #[cfg(target_arch = "x86_64")]
        {
            port_out_u16(0x604, 0x2000);
            port_out_u16(0xB004, 0x2000);
            port_out_u8(0xF4, 0x00);
            loop {
                // SAFETY: Fallback halt after ACPI/debug-exit shutdown request.
                unsafe {
                    asm!("cli; hlt", options(nomem, nostack));
                }
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            // SAFETY: PSCI SYSTEM_OFF (0x8400_0008) over EL1 HVC conduit on QEMU virt.
            unsafe {
                asm!("hvc #0", in("w0") 0x8400_0008u32, options(nomem, nostack));
            }
            loop {
                // SAFETY: Low-power wait fallback after PSCI power-off.
                unsafe {
                    asm!("wfe", options(nomem, nostack));
                }
            }
        }
        #[cfg(target_arch = "riscv64")]
        {
            // SAFETY: OpenSBI SRST system reset extension (eid=0x53525354, fid=0, type=SHUTDOWN).
            unsafe {
                asm!(
                    "ecall",
                    in("a7") 0x5352_5354usize,
                    in("a6") 0usize,
                    in("a0") 0usize,
                    in("a1") 0usize,
                    options(nomem, nostack),
                );
                asm!(
                    "ecall",
                    in("a7") 8usize,
                    in("a6") 0usize,
                    options(nomem, nostack),
                );
            }
            loop {
                // SAFETY: Wait-for-interrupt fallback after SBI shutdown request.
                unsafe {
                    asm!("wfi", options(nomem, nostack));
                }
            }
        }
    }

    pub(crate) fn run(primary_arg: u64, secondary_arg: u64) -> ! {
        uart_init();
        uart_write_str("[ABANTO-KERNEL] bring-up arch=");
        uart_write_str(ACTIVE_ARCH.name);
        uart_write_str(" mmu=higher-half root=");
        uart_write_str(HW_SLOTS.root_tag);
        uart_write_str(" heap=none arg0=");
        uart_write_u64_hex(primary_arg);
        uart_write_str(" arg1=");
        uart_write_u64_hex(secondary_arg);
        uart_write_str("\n");
        probe_boot_framebuffer(primary_arg);
        scan_platform_devices(primary_arg);

        let aos = match probe_guest_slot(
            HW_SLOTS.aos_slot_phys,
            HW_SLOTS.elf_machine,
            AbantoArtifact8Kind::OsAos8,
        ) {
            Some(found) => found,
            None => {
                uart_write_str("[ABANTO-QEMU-FAIL] missing or invalid abanto-os.aos ELF\n");
                arch_power_off();
            }
        };

        let aui = match probe_guest_slot(
            HW_SLOTS.aui_slot_phys,
            HW_SLOTS.elf_machine,
            AbantoArtifact8Kind::GuiAui8,
        ) {
            Some(found) => found,
            None => {
                uart_write_str("[ABANTO-QEMU-FAIL] missing or invalid asutra-gui.aui ELF\n");
                arch_power_off();
            }
        };

        let aep = match probe_guest_slot(
            HW_SLOTS.aep_slot_phys,
            HW_SLOTS.elf_machine,
            AbantoArtifact8Kind::PackageAep8,
        ) {
            Some(found) => found,
            None => {
                uart_write_str("[ABANTO-QEMU-FAIL] missing or invalid hello-world.aep ELF\n");
                arch_power_off();
            }
        };

        let Some(aep_manifest) = aep.aep8_manifest else {
            uart_write_str("[ABANTO-QEMU-FAIL] missing 32-byte Aep8SandboxManifest in .aep\n");
            arch_power_off();
        };

        let akb_env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::KernelAkb8,
            HW_SLOTS.arch_mask,
            ENV8_FLAG_HEADLESS_OK,
            ABANTO_KERNEL_ABI_MINOR,
            64,
            96,
            32,
        );

        let aos_img = build_128b_image(aos.envelope_bytes);
        let aui_img = build_128b_image(aui.envelope_bytes);
        let aep_img = build_128b_image(aep.envelope_bytes);
        let gpu_adm = make_adm8_image(HW_SLOTS.arch_mask);
        let input_adm = make_adm8_image(HW_SLOTS.arch_mask);

        // Verify strict Mode 4 gate rejects abanto-os.aos and accepts standalone asutra-gui.aui.
        if verify_three_binary_launch(
            AbantoBootMode::DirectGuiMode,
            &akb_env,
            128,
            Some((&aos.envelope, 128)),
            Some((&aui.envelope, 128)),
        )
        .is_ok()
        {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 must reject abanto-os.aos\n");
            arch_power_off();
        }
        let Ok(m4_plan) = verify_three_binary_launch(
            AbantoBootMode::DirectGuiMode,
            &akb_env,
            128,
            None,
            Some((&aui.envelope, 128)),
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 direct kernel plan failed\n");
            arch_power_off();
        };
        if !m4_plan.direct_kernel_gui || m4_plan.spawn_os_aos8 {
            uart_write_str("[ABANTO-QEMU-FAIL] invalid Mode 4 plan flags\n");
            arch_power_off();
        }

        // Phase A: Live 4-Way Isolation across Kernel (Ring-0), OS, GUI, and AEP8 App.
        // SAFETY: Single-core early boot holds exclusive mutable access to RT_PHASE_A.
        let rt_4way = unsafe { &mut *RT_PHASE_A.0.get() };
        let Ok(os_dom) = rt_4way.spawn_isolated_abanto_bin(
            DomainId::KERNEL,
            &aos_img,
            HW_SLOTS.root_os_phys,
            0x0040_0000,
            HW_SLOTS.aos_slot_phys,
            0x0041_0000,
            HW_SLOTS.aos_slot_phys + 0x1000,
            AbantoCapRights(AbantoCapRights::READ.0 | AbantoCapRights::IPC_SEND.0),
            None,
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] spawn abanto-os.aos failed\n");
            arch_power_off();
        };
        let Ok(gui_dom) = rt_4way.spawn_isolated_abanto_bin(
            DomainId::KERNEL,
            &aui_img,
            HW_SLOTS.root_gui_phys,
            0x0080_0000,
            HW_SLOTS.aui_slot_phys,
            0x0081_0000,
            HW_SLOTS.aui_slot_phys + 0x1000,
            AbantoCapRights(
                AbantoCapRights::READ.0
                    | AbantoCapRights::WRITE.0
                    | AbantoCapRights::EXECUTE.0
                    | AbantoCapRights::IPC_SEND.0
                    | AbantoCapRights::IPC_RECV.0
                    | AbantoCapRights::DISPLAY_OWN.0
                    | AbantoCapRights::INPUT_OWN.0,
            ),
            None,
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] spawn asutra-gui.aui failed\n");
            arch_power_off();
        };
        let Ok(app_dom) = rt_4way.spawn_sandboxed_aep8(
            DomainId::KERNEL,
            &aep_img,
            &aep_manifest,
            HW_SLOTS.root_app_phys,
            0x00C0_0000,
            HW_SLOTS.aep_slot_phys,
            0x00C1_0000,
            HW_SLOTS.aep_slot_phys + 0x1000,
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] spawn hello-world.aep failed\n");
            arch_power_off();
        };

        if !rt_4way.address_spaces.is_isolated(os_dom.domain_id, gui_dom.domain_id)
            || !rt_4way.address_spaces.is_isolated(gui_dom.domain_id, app_dom.domain_id)
            || !rt_4way.address_spaces.is_isolated(os_dom.domain_id, app_dom.domain_id)
        {
            uart_write_str("[ABANTO-QEMU-FAIL] 4-way address-space isolation invariant failed\n");
            arch_power_off();
        }

        uart_write_str("[ABANTO-4WAY-ISOLATION] ok arch=");
        uart_write_str(ACTIVE_ARCH.name);
        uart_write_str(" root_kind=");
        uart_write_str(HW_SLOTS.root_tag);
        uart_write_str(" akb=");
        uart_write_u64_hex(HW_SLOTS.kernel_root_phys);
        uart_write_str(" aos_asid=");
        uart_write_u64_dec(os_dom.asid as u64);
        uart_write_str(" aui_asid=");
        uart_write_u64_dec(gui_dom.asid as u64);
        uart_write_str(" aep_asid=");
        uart_write_u64_dec(app_dom.asid as u64);
        uart_write_str("\n");

        // Phase B: OS-Free Mode 4 Direct Kernel GUI (asutra-gui.aui + hello-world.aep + zero AOS8).
        // SAFETY: Single-core early boot holds exclusive mutable access to RT_PHASE_B.
        let rt_m4 = unsafe { &mut *RT_PHASE_B.0.get() };
        let Ok(m4) = rt_m4.boot_mode4_direct_gui_runtime(
            &gpu_adm,
            &input_adm,
            &aui_img,
            &aep_img,
            &aep_manifest,
            HW_SLOTS.mmio_gpu_phys,
            HW_SLOTS.mmio_input_phys,
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] boot_mode4_direct_gui_runtime failed\n");
            arch_power_off();
        };

        let mut msg = empty_envelope();
        msg.header.sender = m4.live_aep8_app.endpoint;
        msg.header.receiver = m4.gui_engine.endpoint;
        msg.header.payload_len = 4;
        msg.payload[0] = b'A';
        msg.payload[1] = b'E';
        msg.payload[2] = b'P';
        msg.payload[3] = b'8';
        if rt_m4.ipc.send(msg).is_err() {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 IPC send failed\n");
            arch_power_off();
        }
        let Ok(Some(rx)) = rt_m4.ipc.receive(m4.gui_engine.domain_id, m4.gui_engine.endpoint) else {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 IPC receive failed\n");
            arch_power_off();
        };
        if &rx.payload[..4] != b"AEP8" || m4.has_os_aos8 {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 payload or OS-free invariant failed\n");
            arch_power_off();
        }

        let Ok(gui_bell) = rt_m4
            .doorbells
            .register_doorbell(m4.gui_engine.domain_id, m4.gui_engine.endpoint)
        else {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 doorbell registration failed\n");
            arch_power_off();
        };
        let Ok((grant, kicks)) = rt_m4.grant_borrowed_window_with_doorbell(
            m4.live_aep8_app.domain_id,
            m4.gui_engine.domain_id,
            HW_SLOTS.root_app_phys + 0x0010_0000,
            8192,
            ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
            gui_bell,
        ) else {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 FLAG_BORROWED grant failed\n");
            arch_power_off();
        };
        if !grant.lender_unmapped || !grant.window.is_borrowed() || kicks != 1 {
            uart_write_str("[ABANTO-QEMU-FAIL] Mode 4 zero-copy grant invariant failed\n");
            arch_power_off();
        }

        uart_write_str("[ABANTO-MODE4-DIRECT] ok os_loaded=false gui=asutra-gui.aui aep=hello-world.aep zero_copy=FLAG_BORROWED doorbell_kicks=");
        uart_write_u64_dec(kicks);
        uart_write_str("\n");
        uart_write_str("[ABANTO-QEMU-PASS]\n");

        // Hand off live serial UART I/O to Ring-3 `abanto-os.aos` over the zero-copy
        // lock-free SPSC `AbantoConsoleMailbox` (no CLI logic or halt in Ring-0).
        // SAFETY: Single-core console loop owns exclusive access to `CONSOLE_MAILBOX`.
        let mb = unsafe { &mut *CONSOLE_MAILBOX.0.get() };
        mb.aos_asid = os_dom.asid;
        mb.aui_asid = gui_dom.asid;
        mb.aep_asid = app_dom.asid;

        if let Some(os_console_entry) = load_ring3_os_console_entry(
            HW_SLOTS.aos_slot_phys,
            HW_SLOTS.elf_machine,
            HW_SLOTS.aos_runtime_base,
            HW_SLOTS.aos_runtime_end,
        ) {
            let mb_ptr: *mut AbantoConsoleMailbox = mb;
            loop {
                while let Some(rx_byte) = uart_try_read_byte() {
                    let _ = mb.input_ring.try_push_byte(rx_byte);
                }
                let _ = os_console_entry(mb_ptr);
                while let Some(tx_byte) = mb.tx_ring.try_pop_byte() {
                    uart_write_byte(tx_byte);
                }
                core::hint::spin_loop();
            }
        }

        uart_write_str("[ABANTO-KERNEL] os console entry unavailable; idling\n");
        loop {
            core::hint::spin_loop();
        }
    }
}

/// Runs the bare-metal QEMU / hardware bring-up, 4-way isolation, zero-copy grant,
/// and Mode 4 OS-free proof before cleanly powering off the target machine.
#[cfg(target_os = "none")]
pub fn run_baremetal_bringup(primary_arg: u64, secondary_arg: u64) -> ! {
    hw::run(primary_arg, secondary_arg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{
        AbantoCapRights, AEP8_FLAG_DIRECT_GUI_OK, AEP8_FLAG_EPHEMERAL, ENV8_ARCH_ALL,
        ENV8_FLAG_DIRECT_KERNEL, ENV8_FLAG_ISOLATED_PIE,
    };

    #[test]
    fn scans_elf64_and_aep8_sandbox_manifest_cleanly() {
        let mut buf = [0u8; 256];
        // Minimal ELF64 LE x86_64 header
        buf[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
        buf[4] = 2;
        buf[5] = 1;
        buf[18..20].copy_from_slice(&0x003Eu16.to_le_bytes());

        let env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::PackageAep8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_DIRECT_KERNEL | ENV8_FLAG_ISOLATED_PIE,
            1,
            64,
            96,
            32,
        );
        buf[72..104].copy_from_slice(&env.to_le_bytes());
        let man = Aep8SandboxManifest::new(
            9,
            AEP8_FLAG_DIRECT_GUI_OK | AEP8_FLAG_EPHEMERAL,
            0,
            AbantoCapRights::READ.0 | AbantoCapRights::IPC_SEND.0,
            32,
            1,
        );
        buf[104..136].copy_from_slice(&man.to_le_bytes());

        let parsed = scan_loaded_elf_envelope(&buf, 0x003E, AbantoArtifact8Kind::PackageAep8)
            .expect("valid elf+aep8");
        assert_eq!(parsed.envelope_offset, 72);
        assert_eq!(parsed.envelope, env);
        assert_eq!(parsed.aep8_manifest, Some(man));
        assert_eq!(
            scan_loaded_elf_envelope(&buf, 0x00B7, AbantoArtifact8Kind::PackageAep8),
            None
        );
    }
}
