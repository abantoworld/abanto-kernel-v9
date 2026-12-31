// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Contract: abanto-kernel-abi v1.1.0
// Phase: Phase 1 / Canonical V9 Target Contract
// Status: CONTRACT AUTHORED

//! Original binary interface (ABI) exposed by `ABANTO-KERNEL` (`abanto-kernel.akb`).
//!
//! Independence guarantee: This contract does NOT reference any OS service,
//! filesystem, window manager, GUI primitive, or shell concept.

#![no_std]

pub mod aep8;
pub mod auir;
pub mod envelope8;

use core::mem::{align_of, size_of};

pub use abanto_ipc_protocol::{
    AbantoCapToken, AbantoDoorbellId, AbantoEndpointId, AbantoIpcHeader, AbantoSharedWindow,
    AbantoSpscRingDesc, ABANTO_SHMEM_FLAG_BORROWED, ABANTO_SHMEM_FLAG_READ,
    ABANTO_SHMEM_FLAG_TRANSFER, ABANTO_SHMEM_FLAG_WRITE, FLAG_BORROWED,
};
pub use auir::{
    auir_crc32_with_zeroed_field, resolve_auir_section, AuirHeader, AuirSectionEntry,
    AuirSectionKind, AUIR_FLAG_HAS_UNIVERSAL_IR, AUIR_FORMAT_VERSION, AUIR_HEADER_BYTES,
    AUIR_MAGIC, AUIR_SECTION_ENTRY_BYTES, AUIR_TARGET_ARCH_UNIVERSAL,
};
pub use aep8::{
    Aep8SandboxManifest, AEP8_ALLOWED_CAP_MASK, AEP8_FLAG_DIRECT_GUI_OK, AEP8_FLAG_EPHEMERAL,
    AEP8_FLAG_HEADLESS_OK, AEP8_FLAG_OS_SERVICES_OK, AEP8_SANDBOX_SIZE_BYTES, AEP8_SANDBOX_VERSION,
};
pub use envelope8::{
    pack_abi_version, unpack_abi_version, AbantoArtifact8Kind, AbantoEnvelope8,
    ENVELOPE8_FORMAT_VERSION, ENVELOPE8_SIZE_BYTES, ENV8_ARCH_AARCH64, ENV8_ARCH_ALL,
    ENV8_ARCH_RISCV64, ENV8_ARCH_X86_64, ENV8_FLAG_DIRECT_KERNEL, ENV8_FLAG_HEADLESS_OK,
    ENV8_FLAG_ISOLATED_PIE, ENV8_FLAG_OS_ADAPTER, MAGIC_ADM8, MAGIC_AEP8, MAGIC_AKB8, MAGIC_AOS8,
    MAGIC_AUI8,
};

/// ABI major version for ABANTO-KERNEL v9.0.
pub const ABANTO_KERNEL_ABI_MAJOR: u16 = 1;

/// ABI minor version for ABANTO-KERNEL v9.0 (backward-compatible V9 additions).
pub const ABANTO_KERNEL_ABI_MINOR: u16 = 1;

/// Boot descriptor magic constant ("ABNB").
pub const ABANTO_BOOT_MAGIC: u64 = 0x0000_0000_4142_4E42;

/// Fundamental physical/virtual page quantum (4 KiB baseline).
pub const ABANTO_BASE_PAGE_BYTES: u64 = 4096;

/// Canonical artifact magic for `abanto-kernel.akb` ("AKB1").
pub const ABANTO_ARTIFACT_MAGIC_AKB: u32 = 0x414B_4231;
/// Canonical artifact magic for `abanto-os.aos` ("AOS1").
pub const ABANTO_ARTIFACT_MAGIC_AOS: u32 = 0x414F_5331;
/// Canonical artifact magic for `asutra-gui.aui` ("AUI1").
pub const ABANTO_ARTIFACT_MAGIC_AUI: u32 = 0x4155_4931;

/// Header version for V9 canonical signed artifact envelopes.
pub const ABANTO_ARTIFACT_HEADER_VERSION: u16 = 1;

/// Artifact supports headless / OS-free operation.
pub const ABANTO_ARTIFACT_FLAG_HEADLESS_OK: u16 = 1 << 0;
/// Artifact supports direct Ring-0 kernel attachment (`DirectGuiMode`).
pub const ABANTO_ARTIFACT_FLAG_DIRECT_KERNEL: u16 = 1 << 1;
/// Artifact supports `ABANTO-OS` adapter integration (`GuiMode`).
pub const ABANTO_ARTIFACT_FLAG_OS_ADAPTER: u16 = 1 << 2;
/// Artifact is position-independent (PIE ELF64 payload for Ring-3 domains).
pub const ABANTO_ARTIFACT_FLAG_PIE: u16 = 1 << 3;

/// Supported hardware instruction-set architecture identifiers.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoArchId {
    /// 64-bit x86 (Intel / AMD) backend.
    X86_64 = 1,
    /// 64-bit ARM (AArch64) backend.
    AArch64 = 2,
    /// 64-bit RISC-V (RV64GC) backend.
    RiscV64 = 3,
}

/// Requested initial boot personality passed by `boot-manager`.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoBootMode {
    /// Kernel + minimal diagnostics without user shell or GUI (`abanto-kernel.akb` only).
    MinimalKernel = 0,
    /// Kernel + OS services + independent CLI (`abanto-kernel.akb` + `abanto-os.aos`, zero GUI).
    CliMode = 1,
    /// Kernel + OS services without interactive console or GUI (`abanto-kernel.akb` + `abanto-os.aos`).
    HeadlessMode = 2,
    /// Kernel + OS services + recovery environment.
    RecoveryMode = 3,
    /// Kernel + OS services + independent ASUTRA-GUI session (Mode 3: `.akb` + `.aos` + `.aui`).
    GuiMode = 4,
    /// Direct Kernel GUI mode without ABANTO-OS (Mode 4: `abanto-kernel.akb` + `asutra-gui.aui`).
    DirectGuiMode = 5,
}

/// Canonical ABANTO V9 loadable system artifact classification.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoArtifactKind {
    /// Ring-0 hardware kernel (`abanto-kernel.akb`).
    KernelAkb = 1,
    /// Independent Ring-3 operating system (`abanto-os.aos`).
    OsAos = 2,
    /// Independent Ring-3 GPU-native graphical engine (`asutra-gui.aui`).
    GuiAui = 3,
}

/// Fixed 64-byte signed envelope header shared by `.akb`, `.aos`, and `.aui` images.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoArtifactHeader {
    /// Artifact magic (`ABANTO_ARTIFACT_MAGIC_{AKB,AOS,AUI}`).
    pub magic: u32,
    /// Container envelope format version (`ABANTO_ARTIFACT_HEADER_VERSION`).
    pub header_version: u16,
    /// Target CPU instruction-set architecture (`AbantoArchId`).
    pub arch_id: u16,
    /// Canonical artifact kind (`AbantoArtifactKind`).
    pub artifact_kind: u16,
    /// Capability/mode flags (`ABANTO_ARTIFACT_FLAG_*`).
    pub flags: u16,
    /// Expected `abanto-kernel-abi` major version.
    pub abi_major: u16,
    /// Expected `abanto-kernel-abi` minor version.
    pub abi_minor: u16,
    /// Monotonic anti-rollback security epoch.
    pub security_epoch: u64,
    /// Virtual entry address (higher-half for `.akb`, PIE offset/VA for `.aos`/`.aui`).
    pub entry_vaddr: u64,
    /// Byte offset to the executable payload segments within the image.
    pub payload_offset: u64,
    /// Byte length of the executable payload.
    pub payload_bytes: u64,
    /// Byte offset to the static section/capability descriptor table.
    pub section_table_offset: u64,
    /// Byte offset to the cryptographic signature block.
    pub sig_offset: u32,
    /// Byte length of the cryptographic signature block.
    pub sig_bytes: u32,
}

impl AbantoArtifactHeader {
    /// Validates structural bounds, magic/kind consistency, and arithmetic overflow invariants.
    pub const fn validate(&self, total_image_bytes: u64) -> Result<(), AbantoKernelError> {
        let expected_magic = match self.artifact_kind {
            1 => ABANTO_ARTIFACT_MAGIC_AKB,
            2 => ABANTO_ARTIFACT_MAGIC_AOS,
            3 => ABANTO_ARTIFACT_MAGIC_AUI,
            _ => return Err(AbantoKernelError::InvalidArgument),
        };
        if self.magic != expected_magic || self.header_version != ABANTO_ARTIFACT_HEADER_VERSION {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.abi_major != ABANTO_KERNEL_ABI_MAJOR {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.arch_id < 1 || self.arch_id > 3 {
            return Err(AbantoKernelError::UnsupportedArch);
        }
        if self.payload_offset < (size_of::<Self>() as u64) || self.payload_bytes == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let payload_end = match self.payload_offset.checked_add(self.payload_bytes) {
            Some(end) => end,
            None => return Err(AbantoKernelError::InvalidArgument),
        };
        if payload_end > total_image_bytes {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.section_table_offset < (size_of::<Self>() as u64)
            || self.section_table_offset > total_image_bytes
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let sig_end = match (self.sig_offset as u64).checked_add(self.sig_bytes as u64) {
            Some(end) => end,
            None => return Err(AbantoKernelError::InvalidArgument),
        };
        if self.sig_bytes == 0
            || (self.sig_offset as u64) < payload_end
            || sig_end > total_image_bytes
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(())
    }
}

/// Classification of physical memory segments handed from firmware/bootloader.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoMemoryKind {
    /// Memory available for kernel allocator and user domains.
    Usable = 1,
    /// Reclaimable after bootloader handoff completes.
    BootReclaimable = 2,
    /// Reserved by platform firmware or hardware registers.
    PlatformReserved = 3,
    /// Active kernel executable image and static data.
    KernelImage = 4,
    /// Firmware-provided linear framebuffer (optional; zero if headless).
    Framebuffer = 5,
    /// Unusable or hardware-flagged defective region.
    Defective = 6,
}

/// One physical memory range inside the boot memory map.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoMemoryRegion {
    /// Physical start address (page-aligned for usable regions).
    pub phys_start: u64,
    /// Length in bytes.
    pub byte_len: u64,
    /// Region classification (`AbantoMemoryKind`).
    pub kind: u32,
    /// Reserved architecture-neutral flags.
    pub flags: u32,
}

/// Architecture-neutral boot handoff structure delivered to `abanto_kernel_entry`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoBootDescriptor {
    /// Must equal `ABANTO_BOOT_MAGIC`.
    pub magic: u64,
    /// ABI major version expected by the bootloader.
    pub abi_major: u16,
    /// ABI minor version expected by the bootloader.
    pub abi_minor: u16,
    /// Hardware architecture identifier (`AbantoArchId`).
    pub arch_id: u16,
    /// Requested boot personality (`AbantoBootMode`).
    pub boot_mode: u16,
    /// Physical pointer to an array of `AbantoMemoryRegion`.
    pub memory_map_ptr: u64,
    /// Number of valid entries in the memory map array.
    pub memory_map_len: u32,
    /// Number of logical CPU cores discovered by firmware (0 if unknown).
    pub logical_cpu_hint: u32,
    /// Optional ACPI RSDP or Flattened Device Tree physical address.
    pub platform_table_phys: u64,
    /// Optional boot framebuffer physical base address (0 if absent).
    pub framebuffer_phys: u64,
    /// Optional boot framebuffer dimensions packed as `(width << 32) | height`.
    pub framebuffer_dims: u64,
    /// Reserved for future firmware handoff extensions (must be zero in v1.0).
    pub reserved: u64,
}

/// Original ABANTO kernel system-call numbers.
///
/// Calling convention contract (implemented per-arch in Phase 2/7):
/// - x86_64: `syscall` / original trap vector with ID in `rax`, args in `rdi, rsi, rdx, r10, r8, r9`
/// - AArch64: `svc #0x41` with ID in `x8`, args in `x0..x5`
/// - RISC-V 64: `ecall` with ID in `a7`, args in `a0..a5`
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoSyscallId {
    /// Yield remaining execution quantum of the calling thread.
    ThreadYield = 0x0001,
    /// Terminate calling thread with an explicit status code.
    ThreadExit = 0x0002,
    /// Spawn a new execution thread inside an authorized domain.
    ThreadCreate = 0x0003,
    /// Spawn a capability-isolated Ring-3 protection domain (`DOMAIN_SPAWN`).
    DomainCreate = 0x0004,
    /// Tear down an owned Ring-3 protection domain and reclaim its frames.
    DomainDestroy = 0x0005,
    /// Bind an IPC fault notification endpoint to an owned domain.
    DomainFaultBind = 0x0006,
    /// Create a fresh capability-guarded IPC endpoint.
    IpcEndpointCreate = 0x0101,
    /// Transmit an `AbantoIpcEnvelope` to a target endpoint.
    IpcSend = 0x0102,
    /// Receive an `AbantoIpcEnvelope` from an owned endpoint.
    IpcReceive = 0x0103,
    /// Perform an atomic request-reply IPC transaction.
    IpcCall = 0x0104,
    /// Register a zero-copy fastpath doorbell signaling a lock-free SPSC ring.
    DoorbellRegister = 0x0105,
    /// Ring a capability-authorized fastpath doorbell with zero payload copy.
    DoorbellRing = 0x0106,
    /// Allocate virtual memory pages backed by zeroed physical frames.
    MemMapAnon = 0x0201,
    /// Unmap previously mapped virtual pages from the caller's address space.
    MemUnmap = 0x0202,
    /// Create a zero-copy shared-memory grant handle (`FLAG_BORROWED` or transfer).
    MemGrantCreate = 0x0203,
    /// Update page permissions for an owned mapping (W^X enforced).
    MemProtect = 0x0204,
    /// Map a delegated `AbantoSharedWindow` into the caller's virtual address space.
    SharedWindowMap = 0x0205,
    /// Unmap a delegated `AbantoSharedWindow` from the caller's virtual address space.
    SharedWindowUnmap = 0x0206,
    /// Map a capability-scoped MMIO aperture into an isolated driver domain (`MMIO_MAP`).
    MmioMap = 0x0207,
    /// Pin and register an IOMMU-bounded DMA buffer window (`DMA_MAP`).
    DmaWindowCreate = 0x0208,
    /// Perform cache clean/invalidate synchronization for an active DMA window (`DMA_MAP`).
    DmaWindowSync = 0x0209,
    /// Return a previously lent `FLAG_BORROWED` zero-copy page grant back to its lender.
    MemGrantReturn = 0x020A,
    /// Derive a strictly attenuated capability token from an existing token.
    CapAttenuate = 0x0301,
    /// Revoke a capability token and invalidate derived descendants.
    CapRevoke = 0x0302,
    /// Inspect rights metadata for a capability token held by the caller.
    CapInspect = 0x0303,
    /// Query monotonic kernel clock ticks in nanoseconds.
    ClockMonotonicNs = 0x0401,
    /// Bind an authorized hardware IRQ line to a driver notification handle (`IRQ_BIND`).
    IrqBind = 0x0402,
    /// Wait for delivery of a bound hardware interrupt (`IRQ_BIND`).
    IrqWait = 0x0403,
    /// Acknowledge completion of a bound hardware interrupt (`IRQ_BIND`).
    IrqAck = 0x0404,
    /// Emit a bounded diagnostic text record to the kernel recovery ring.
    DiagWrite = 0x0501,
    /// Query ABI version, active granule, and architecture identity.
    KernelInfo = 0x0502,
    /// Query boot/GOP linear framebuffer metadata (`DISPLAY_OWN`).
    DisplayQuery = 0x0601,
    /// Acquire and map the exclusive single-owner scanout lease (`DISPLAY_OWN`).
    DisplayMap = 0x0602,
    /// Release the active scanout lease cleanly (`DISPLAY_OWN`).
    DisplayLeaseRelease = 0x0603,
    /// Request an authorized platform power state transition (`POWER_CTRL`).
    PowerTransition = 0x0604,
}

/// Architecture-neutral kernel syscall result codes.
#[repr(i64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoKernelError {
    /// Call completed successfully.
    Ok = 0,
    /// Unknown or unsupported syscall identifier.
    InvalidSyscall = -1,
    /// One or more arguments violated alignment, range, or pointer rules.
    InvalidArgument = -2,
    /// Caller lacked the required capability rights.
    CapabilityDenied = -3,
    /// Physical or virtual memory could not satisfy the request.
    OutOfMemory = -4,
    /// Target object (domain, thread, endpoint, grant) was not found.
    NotFound = -5,
    /// Resource is temporarily busy or queue capacity is full.
    Busy = -6,
    /// Blocking operation exceeded its requested timeout.
    TimedOut = -7,
    /// Operation is not supported on this architecture backend.
    UnsupportedArch = -8,
    /// Internal kernel recovery boundary intercepted a fault.
    FaultRecovered = -9,
    /// Requested exclusive lease (e.g., `DISPLAY_OWN` or `INPUT_OWN`) is already held.
    LeaseHeld = -10,
    /// Target object is in an invalid lifecycle state for the requested operation.
    InvalidState = -11,
    /// Address or length did not match the active hardware translation granule.
    GranuleMismatch = -12,
}

/// Fixed register frame passed across the architecture trap boundary.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoSyscallFrame {
    /// Syscall identifier (`AbantoSyscallId`).
    pub id: u64,
    /// Six general-purpose ABI argument slots.
    pub args: [u64; 6],
    /// Return status (`AbantoKernelError as i64`) or positive value.
    pub ret: i64,
    /// Optional secondary return word (e.g., mapped address or token handle).
    pub ret_aux: u64,
}

/// Capability permission bitmask enforced by the kernel security monitor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoCapRights(pub u64);

impl AbantoCapRights {
    /// Allows reading mapped memory or inspecting object state.
    pub const READ: Self = Self(1 << 0);
    /// Allows writing mapped memory or mutating object state.
    pub const WRITE: Self = Self(1 << 1);
    /// Allows instruction execution inside a mapped code region.
    pub const EXECUTE: Self = Self(1 << 2);
    /// Allows issuing IPC transmissions on an endpoint capability.
    pub const IPC_SEND: Self = Self(1 << 3);
    /// Allows receiving IPC frames on an endpoint capability.
    pub const IPC_RECV: Self = Self(1 << 4);
    /// Allows binding a hardware IRQ line inside a driver domain.
    pub const IRQ_BIND: Self = Self(1 << 5);
    /// Allows configuring DMA transfers on an explicitly assigned device window.
    pub const DMA_MAP: Self = Self(1 << 6);
    /// Allows creating derived tokens with equal or strictly fewer rights.
    pub const ATTENUATE: Self = Self(1 << 7);
    /// Allows creating and supervising isolated Ring-3 protection domains.
    pub const DOMAIN_SPAWN: Self = Self(1 << 8);
    /// Allows mapping explicitly bounded device MMIO pages in a driver domain.
    pub const MMIO_MAP: Self = Self(1 << 9);
    /// Allows holding the exclusive single-owner physical display scanout lease.
    pub const DISPLAY_OWN: Self = Self(1 << 10);
    /// Allows requesting system power/thermal state transitions.
    pub const POWER_CTRL: Self = Self(1 << 11);
    /// Allows claiming primary foreground HID input focus delivery.
    pub const INPUT_OWN: Self = Self(1 << 12);

    /// Returns a new right mask restricted to the intersection of `self` and `mask`.
    #[inline]
    pub const fn restrict(self, mask: Self) -> Self {
        Self(self.0 & mask.0)
    }

    /// Returns `true` when `child` grants no rights absent from `self`.
    #[inline]
    pub const fn is_superset_of(self, child: Self) -> bool {
        (child.0 & !self.0) == 0
    }
}

// Compile-time wire layout assertions.
const _: [(); 24] = [(); size_of::<AbantoMemoryRegion>()];
const _: [(); 64] = [(); size_of::<AbantoBootDescriptor>()];
const _: [(); 64] = [(); size_of::<AbantoArtifactHeader>()];
const _: [(); 8] = [(); align_of::<AbantoArtifactHeader>()];
const _: [(); 72] = [(); size_of::<AbantoSyscallFrame>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_attenuation_monotonic() {
        let parent = AbantoCapRights(
            AbantoCapRights::READ.0
                | AbantoCapRights::WRITE.0
                | AbantoCapRights::DISPLAY_OWN.0
                | AbantoCapRights::ATTENUATE.0,
        );
        let child = parent.restrict(AbantoCapRights::READ);
        assert!(parent.is_superset_of(child));
        assert!(!child.is_superset_of(AbantoCapRights::WRITE));
        assert!(parent.is_superset_of(AbantoCapRights::DISPLAY_OWN));
    }

    #[test]
    fn artifact_header_validation_enforces_bounds_and_kind() {
        let hdr = AbantoArtifactHeader {
            magic: ABANTO_ARTIFACT_MAGIC_AUI,
            header_version: ABANTO_ARTIFACT_HEADER_VERSION,
            arch_id: AbantoArchId::AArch64 as u16,
            artifact_kind: AbantoArtifactKind::GuiAui as u16,
            flags: ABANTO_ARTIFACT_FLAG_DIRECT_KERNEL | ABANTO_ARTIFACT_FLAG_PIE,
            abi_major: ABANTO_KERNEL_ABI_MAJOR,
            abi_minor: ABANTO_KERNEL_ABI_MINOR,
            security_epoch: 1,
            entry_vaddr: 0x40_0000,
            payload_offset: 64,
            payload_bytes: 4096,
            section_table_offset: 4000,
            sig_offset: 4160,
            sig_bytes: 64,
        };
        assert_eq!(hdr.validate(4224), Ok(()));
        assert_eq!(hdr.validate(4200), Err(AbantoKernelError::InvalidArgument));

        let mut mismatch = hdr;
        mismatch.magic = ABANTO_ARTIFACT_MAGIC_AOS;
        assert_eq!(mismatch.validate(4224), Err(AbantoKernelError::InvalidArgument));
    }
}
