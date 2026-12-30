// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Multi-Architecture Backend — x86_64)
// Environment: #![no_std], zero unsafe, zero alloc

//! `x86_64` Multi-Architecture Backend contract:
//! - Higher-half layout constants synced strictly with `arch/x86_64/linker.ld`
//! - `CR3` paging root & 4/5-level PTE encoding enforcing strict `W^X`
//! - `xAPIC`/`x2APIC` register offsets and interrupt controller state contract
//! - Early boot & syscall register convention (`syscall`, `rax`/`rdi..r9`)

use abanto_kernel_abi::{AbantoArtifact8Kind, AbantoArchId, AbantoKernelError};

use crate::hal::{ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_4K};
use crate::kernel_core::paging::{
    PageMappingSpec, PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_READ, PAGE_PERM_USER,
    PAGE_PERM_WRITE,
};

/// Canonical descriptor for the unified `x86_64` backend.
pub const X86_64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AbantoArchId::X86_64,
    name: "x86_64",
    default_granule: PageGranule::K4,
    supported_granules_mask: GRANULE_FLAG_4K,
    syscall_trap: "syscall",
    primary_firmware: FirmwareKind::Uefi,
    paging_modes: "4/5-level paging",
    interrupt_controller: "xAPIC/x2APIC",
    strict_alignment: false,
    portable_atomic_bits: 64,
};

/// Canonical higher-half virtual base matching `arch/x86_64/linker.ld`.
pub const X86_64_KERNEL_VIRT_BASE: u64 = 0xFFFF_FFFF_8000_0000;
/// Physical load base matching `arch/x86_64/linker.ld`.
pub const X86_64_KERNEL_PHYS_BASE: u64 = 0x0010_0000;
/// Default 64 KiB early boot stack size matching `arch/x86_64/linker.ld`.
pub const X86_64_BOOT_STACK_BYTES: usize = 65_536;

/// `x86_64` paging entry flag: Present.
pub const X86_PTE_PRESENT: u64 = 1 << 0;
/// `x86_64` paging entry flag: Read/Write.
pub const X86_PTE_WRITABLE: u64 = 1 << 1;
/// `x86_64` paging entry flag: User/Supervisor (Ring-3 accessible).
pub const X86_PTE_USER: u64 = 1 << 2;
/// `x86_64` paging entry flag: Write-Through (used for MMIO uncached windows).
pub const X86_PTE_WRITE_THROUGH: u64 = 1 << 3;
/// `x86_64` paging entry flag: Cache Disable (used for MMIO uncached windows).
pub const X86_PTE_CACHE_DISABLE: u64 = 1 << 4;
/// `x86_64` paging entry flag: No-Execute (`NX`, bit 63).
pub const X86_PTE_NO_EXECUTE: u64 = 1 << 63;
/// Physical frame address mask covering bits `12..51` on 4 KiB entries.
pub const X86_PTE_ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

/// Default Local xAPIC MMIO aperture physical base address.
pub const X86_XAPIC_DEFAULT_PHYS_BASE: u64 = 0xFEE0_0000;
/// Local xAPIC register offset: APIC ID register.
pub const X86_XAPIC_REG_ID: u32 = 0x0020;
/// Local xAPIC register offset: End-Of-Interrupt (EOI) register.
pub const X86_XAPIC_REG_EOI: u32 = 0x00B0;
/// Local xAPIC register offset: Spurious Interrupt Vector Register (SVR).
pub const X86_XAPIC_REG_SVR: u32 = 0x00F0;
/// Local xAPIC register offset: LVT Timer entry.
pub const X86_XAPIC_REG_LVT_TIMER: u32 = 0x0320;
/// Total architectural IDT interrupt vector slots.
pub const X86_IDT_VECTOR_COUNT: usize = 256;
/// First hardware external IRQ vector after CPU exceptions (`0..31`).
pub const X86_EXTERNAL_IRQ_BASE: u8 = 32;

/// Encoded `CR3` paging root register value (4 KiB aligned root + optional PCID).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X86Cr3Value(pub u64);

impl X86Cr3Value {
    /// Constructs a validated `CR3` value enforcing 4 KiB alignment and non-zero root.
    pub const fn new(root_phys: u64, pcid: u16) -> Result<Self, AbantoKernelError> {
        if root_phys == 0 || (root_phys & !X86_PTE_ADDR_MASK) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        if pcid > 0x0FFF {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(Self(root_phys | (pcid as u64)))
    }

    /// Returns the physical base address of the PML4/PML5 root table.
    #[inline]
    pub const fn root_phys(self) -> u64 {
        self.0 & X86_PTE_ADDR_MASK
    }

    /// Returns the encoded 12-bit PCID tag.
    #[inline]
    pub const fn pcid(self) -> u16 {
        (self.0 & 0x0FFF) as u16
    }
}

/// Encodes a validated [`PageMappingSpec`] into an `x86_64` 4 KiB leaf PTE.
///
/// Strictly enforces `W^X`, user-space boundaries, and `AEP8` MMIO prohibition.
pub const fn encode_x86_pte(
    spec: &PageMappingSpec,
    owner_kind: AbantoArtifact8Kind,
) -> Result<u64, AbantoKernelError> {
    if let Err(err) = spec.validate(PageGranule::K4, owner_kind) {
        return Err(err);
    }
    if (spec.perms & PAGE_PERM_READ) == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let mut entry = (spec.phys_addr & X86_PTE_ADDR_MASK) | X86_PTE_PRESENT;
    if (spec.perms & PAGE_PERM_WRITE) != 0 {
        entry |= X86_PTE_WRITABLE;
    }
    if (spec.perms & PAGE_PERM_USER) != 0 {
        entry |= X86_PTE_USER;
    }
    if (spec.perms & PAGE_PERM_EXEC) == 0 {
        entry |= X86_PTE_NO_EXECUTE;
    }
    if (spec.perms & PAGE_PERM_DEVICE) != 0 {
        entry |= X86_PTE_WRITE_THROUGH | X86_PTE_CACHE_DISABLE;
    }
    Ok(entry)
}

/// Pure `#![no_std]` state model for an `xAPIC`/`x2APIC` local interrupt controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XApicState {
    /// Physical MMIO base of the local APIC block.
    pub mmio_base: u64,
    /// True when `x2APIC` MSR transport mode is active.
    pub x2apic_enabled: bool,
    /// True when maskable interrupts are locally enabled on the current core.
    pub local_irq_enabled: bool,
    /// Last vector acknowledged via EOI.
    pub last_eoi_vector: u8,
}

impl XApicState {
    /// Creates an initially masked `xAPIC` state aligned to a 4 KiB page.
    pub const fn new(mmio_base: u64, x2apic_enabled: bool) -> Result<Self, AbantoKernelError> {
        if mmio_base == 0 || (mmio_base & 0xFFF) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        Ok(Self {
            mmio_base,
            x2apic_enabled,
            local_irq_enabled: false,
            last_eoi_vector: 0,
        })
    }

    /// Validates and records completion of external interrupt vector `vector`.
    pub fn record_eoi(&mut self, vector: u8) -> Result<(), AbantoKernelError> {
        if vector < X86_EXTERNAL_IRQ_BASE {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.last_eoi_vector = vector;
        Ok(())
    }
}

/// Canonical 64-bit GDT segment selectors for Ring-0 (`AKB8`) and Ring-3 (`AOS8`/`AUI8`/`ADM8`/`AEP8`).
pub const X86_GDT_SEL_NULL: u16 = 0x00;
/// Ring-0 64-bit code segment selector.
pub const X86_GDT_SEL_KCODE64: u16 = 0x08;
/// Ring-0 64-bit data segment selector.
pub const X86_GDT_SEL_KDATA64: u16 = 0x10;
/// Ring-3 64-bit data segment selector (`RPL = 3`).
pub const X86_GDT_SEL_UDATA64: u16 = 0x1B;
/// Ring-3 64-bit code segment selector (`RPL = 3`).
pub const X86_GDT_SEL_UCODE64: u16 = 0x23;
/// Local APIC register offset: Timer Initial Count.
pub const X86_XAPIC_REG_TIMER_INIT_COUNT: u32 = 0x0380;
/// Local APIC register offset: Timer Divide Configuration.
pub const X86_XAPIC_REG_TIMER_DIV_CFG: u32 = 0x03E0;
/// Local APIC register offset: Interrupt Command Register low word (`ICR_LO`).
pub const X86_XAPIC_REG_ICR_LO: u32 = 0x0300;
/// Local APIC register offset: Interrupt Command Register high word (`ICR_HI`).
pub const X86_XAPIC_REG_ICR_HI: u32 = 0x0310;

/// Encoded 16-byte `x86_64` IDT interrupt/trap gate descriptor.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X86IdtGate {
    /// Handler bits `0..15`.
    pub offset_low: u16,
    /// Target code segment selector (typically [`X86_GDT_SEL_KCODE64`]).
    pub selector: u16,
    /// Interrupt Stack Table index (`0..=7`).
    pub ist: u8,
    /// Gate type and privilege attributes (`0x8E` interrupt, `0x8F` trap).
    pub type_attr: u8,
    /// Handler bits `16..31`.
    pub offset_mid: u16,
    /// Handler bits `32..63`.
    pub offset_high: u32,
    /// Architectural reserved word (must remain zero).
    pub reserved: u32,
}

impl X86IdtGate {
    /// Constructs a validated 64-bit Ring-0 interrupt gate descriptor (`type_attr = 0x8E`).
    pub const fn interrupt_gate(handler_addr: u64, ist_index: u8) -> Result<Self, AbantoKernelError> {
        if handler_addr == 0 || ist_index > 7 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(Self {
            offset_low: (handler_addr & 0xFFFF) as u16,
            selector: X86_GDT_SEL_KCODE64,
            ist: ist_index,
            type_attr: 0x8E,
            offset_mid: ((handler_addr >> 16) & 0xFFFF) as u16,
            offset_high: (handler_addr >> 32) as u32,
            reserved: 0,
        })
    }

    /// Reconstructs the encoded 64-bit handler virtual address.
    #[inline]
    pub const fn handler_addr(self) -> u64 {
        (self.offset_low as u64)
            | ((self.offset_mid as u64) << 16)
            | ((self.offset_high as u64) << 32)
    }
}

/// Validated `x86_64` Local APIC periodic/one-shot timer configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X86ApicTimerConfig {
    /// Assigned IDT vector (`>= X86_EXTERNAL_IRQ_BASE`).
    pub vector: u8,
    /// True for periodic mode, false for one-shot mode.
    pub periodic: bool,
    /// Divide configuration value (`0x03` = divide by 16).
    pub divide_config: u32,
    /// Non-zero initial reload counter.
    pub initial_count: u32,
}

impl X86ApicTimerConfig {
    /// Validates and encodes the `LVT_TIMER` register word.
    pub const fn encode_lvt(&self) -> Result<u32, AbantoKernelError> {
        if self.vector < X86_EXTERNAL_IRQ_BASE || self.initial_count == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mode_bit = if self.periodic { 1u32 << 17 } else { 0u32 };
        Ok(mode_bit | (self.vector as u32))
    }
}

/// Encodes an `xAPIC` `ICR_LO` command for an `INIT` IPI (`delivery = 0b101`, `assert = 1`).
#[inline]
pub const fn x86_encode_icr_init() -> u32 {
    0x0000_4500
}

/// Encodes an `xAPIC` `ICR_LO` command for a `SIPI` IPI targeting 4 KiB-aligned trampoline `phys_page`.
pub const fn x86_encode_icr_sipi(trampoline_phys: u64) -> Result<u32, AbantoKernelError> {
    if (trampoline_phys & 0xFFF) != 0 || trampoline_phys >= 0x0010_0000 {
        return Err(AbantoKernelError::GranuleMismatch);
    }
    let vector = (trampoline_phys >> 12) as u32;
    Ok(0x0000_4600 | vector)
}

/// Canonical `x86_64` bare-metal `_start` bootstrap trampoline via `core::arch::global_asm!`.
///
/// Active strictly on freestanding `target_os = "none"` builds so host `cargo test`
/// executes cleanly without attempting privileged instructions on the host OS.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
core::arch::global_asm!(
    ".section .text.boot, \"ax\"",
    ".global _start",
    ".extern abanto_kernel_entry",
    "_start:",
    "    cli",
    "    cld",
    "    jmp abanto_kernel_entry",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_x86_cr3_and_wx_pte_rules() {
        let cr3 = X86Cr3Value::new(0x0020_0000, 7).expect("valid CR3");
        assert_eq!(cr3.root_phys(), 0x0020_0000);
        assert_eq!(cr3.pcid(), 7);
        assert_eq!(X86Cr3Value::new(0x0020_0001, 0), Err(AbantoKernelError::GranuleMismatch));

        let exec_spec = PageMappingSpec {
            virt_addr: 0x40_0000,
            phys_addr: 0x50_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        let exec_pte = encode_x86_pte(&exec_spec, AbantoArtifact8Kind::PackageAep8).expect("rx ok");
        assert_eq!(exec_pte & X86_PTE_NO_EXECUTE, 0);
        assert_ne!(exec_pte & X86_PTE_USER, 0);
        assert_eq!(exec_pte & X86_PTE_WRITABLE, 0);

        let data_spec = PageMappingSpec {
            virt_addr: 0x41_0000,
            phys_addr: 0x51_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_USER,
        };
        let data_pte = encode_x86_pte(&data_spec, AbantoArtifact8Kind::PackageAep8).expect("rw ok");
        assert_ne!(data_pte & X86_PTE_NO_EXECUTE, 0);
        assert_ne!(data_pte & X86_PTE_WRITABLE, 0);

        let wx_spec = PageMappingSpec {
            virt_addr: 0x42_0000,
            phys_addr: 0x52_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        assert_eq!(
            encode_x86_pte(&wx_spec, AbantoArtifact8Kind::PackageAep8),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }

    #[test]
    fn validates_xapic_state_and_eoi_vector_bounds() {
        let mut apic = XApicState::new(X86_XAPIC_DEFAULT_PHYS_BASE, false).expect("valid xapic");
        assert_eq!(apic.record_eoi(14), Err(AbantoKernelError::InvalidArgument));
        assert_eq!(apic.record_eoi(32), Ok(()));
        assert_eq!(apic.last_eoi_vector, 32);
    }

    #[test]
    fn encodes_gdt_idt_timer_and_smp_init_sipi() {
        let handler = 0xFFFF_FFFF_8010_2340u64;
        let gate = X86IdtGate::interrupt_gate(handler, 1).expect("valid idt gate");
        assert_eq!(gate.selector, X86_GDT_SEL_KCODE64);
        assert_eq!(gate.handler_addr(), handler);
        assert_eq!(gate.reserved, 0);
        assert_eq!(X86IdtGate::interrupt_gate(handler, 9), Err(AbantoKernelError::InvalidArgument));

        let timer = X86ApicTimerConfig {
            vector: 48,
            periodic: true,
            divide_config: 0x03,
            initial_count: 100_000,
        };
        assert_eq!(timer.encode_lvt(), Ok((1u32 << 17) | 48));

        assert_eq!(x86_encode_icr_init(), 0x0000_4500);
        assert_eq!(x86_encode_icr_sipi(0x0000_8000), Ok(0x0000_4608));
        assert_eq!(x86_encode_icr_sipi(0x0020_0000), Err(AbantoKernelError::GranuleMismatch));
    }
}
