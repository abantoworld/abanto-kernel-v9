// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Contract: auk-kernel-abi v1.0.0
// Phase: Phase 1 — Foundation Contract (Original Design)
// Status: CONTRACT AUTHORED (Host/bare-metal rustc verification pending PC toolchain)

//! Original binary interface (ABI) exposed by `ABANTO-KERNEL`.
//!
//! Independence guarantee: This contract does NOT reference any OS service,
//! filesystem, window manager, GUI primitive, or shell concept.

#![no_std]

pub use auk_ipc_protocol::{AukCapToken, AukEndpointId, AukIpcHeader};

/// ABI major version for ABANTO-KERNEL v9.0.
pub const AUK_KERNEL_ABI_MAJOR: u16 = 1;

/// ABI minor version for ABANTO-KERNEL v9.0.
pub const AUK_KERNEL_ABI_MINOR: u16 = 0;

/// Boot descriptor magic constant ("AUKB").
pub const AUK_BOOT_MAGIC: u64 = 0x0000_0000_4155_4B42;

/// Fundamental physical/virtual page quantum (4 KiB baseline).
pub const AUK_BASE_PAGE_BYTES: u64 = 4096;

/// Supported hardware instruction-set architecture identifiers.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukArchId {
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
pub enum AukBootMode {
    /// Kernel + minimal diagnostics without user shell or GUI.
    MinimalKernel = 0,
    /// Kernel + OS services + independent CLI (no GUI loaded).
    CliMode = 1,
    /// Kernel + OS services without interactive console or GUI.
    HeadlessMode = 2,
    /// Kernel + OS services + recovery environment.
    RecoveryMode = 3,
    /// Kernel + OS services + independent ASUTRA-GUI session.
    GuiMode = 4,
}

/// Classification of physical memory segments handed from firmware/bootloader.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukMemoryKind {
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
pub struct AukMemoryRegion {
    /// Physical start address (page-aligned for usable regions).
    pub phys_start: u64,
    /// Length in bytes.
    pub byte_len: u64,
    /// Region classification (`AukMemoryKind`).
    pub kind: u32,
    /// Reserved architecture-neutral flags.
    pub flags: u32,
}

/// Architecture-neutral boot handoff structure delivered to `abanto_kernel_entry`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukBootDescriptor {
    /// Must equal `AUK_BOOT_MAGIC`.
    pub magic: u64,
    /// ABI major version expected by the bootloader.
    pub abi_major: u16,
    /// ABI minor version expected by the bootloader.
    pub abi_minor: u16,
    /// Hardware architecture identifier (`AukArchId`).
    pub arch_id: u16,
    /// Requested boot personality (`AukBootMode`).
    pub boot_mode: u16,
    /// Physical pointer to an array of `AukMemoryRegion`.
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

/// Original AUK kernel system-call numbers.
///
/// Calling convention contract (implemented per-arch in Phase 2/7):
/// - x86_64: `syscall` / original trap vector with ID in `rax`, args in `rdi, rsi, rdx, r10, r8, r9`
/// - AArch64: `svc #0x41` with ID in `x8`, args in `x0..x5`
/// - RISC-V 64: `ecall` with ID in `a7`, args in `a0..a5`
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukSyscallId {
    /// Yield remaining execution quantum of the calling thread.
    ThreadYield = 0x0001,
    /// Terminate calling thread with an explicit status code.
    ThreadExit = 0x0002,
    /// Spawn a new execution thread inside an authorized domain.
    ThreadCreate = 0x0003,
    /// Create a fresh capability-guarded IPC endpoint.
    IpcEndpointCreate = 0x0101,
    /// Transmit an `AukIpcEnvelope` to a target endpoint.
    IpcSend = 0x0102,
    /// Receive an `AukIpcEnvelope` from an owned endpoint.
    IpcReceive = 0x0103,
    /// Perform an atomic request-reply IPC transaction.
    IpcCall = 0x0104,
    /// Allocate virtual memory pages backed by zeroed physical frames.
    MemMapAnon = 0x0201,
    /// Unmap previously mapped virtual pages from the caller's address space.
    MemUnmap = 0x0202,
    /// Create a shared-memory grant handle for explicit IPC transfer.
    MemGrantCreate = 0x0203,
    /// Derive a strictly attenuated capability token from an existing token.
    CapAttenuate = 0x0301,
    /// Revoke a capability token and invalidate derived descendants.
    CapRevoke = 0x0302,
    /// Query monotonic kernel clock ticks in nanoseconds.
    ClockMonotonicNs = 0x0401,
    /// Emit a bounded diagnostic text record to the kernel recovery ring.
    DiagWrite = 0x0501,
    /// Query ABI version and architecture identity.
    KernelInfo = 0x0502,
}

/// Architecture-neutral kernel syscall result codes.
#[repr(i64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukKernelError {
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
}

/// Fixed register frame passed across the architecture trap boundary.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukSyscallFrame {
    /// Syscall identifier (`AukSyscallId`).
    pub id: u64,
    /// Six general-purpose ABI argument slots.
    pub args: [u64; 6],
    /// Return status (`AukKernelError as i64`) or positive value.
    pub ret: i64,
    /// Optional secondary return word (e.g., mapped address or token handle).
    pub ret_aux: u64,
}

/// Capability permission bitmask enforced by the kernel security monitor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukCapRights(pub u64);

impl AukCapRights {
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

const _: [(); 24] = [(); core::mem::size_of::<AukMemoryRegion>()];
const _: [(); 64] = [(); core::mem::size_of::<AukBootDescriptor>()];
const _: [(); 72] = [(); core::mem::size_of::<AukSyscallFrame>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_attenuation_monotonic() {
        let parent = AukCapRights(AukCapRights::READ.0 | AukCapRights::WRITE.0 | AukCapRights::ATTENUATE.0);
        let child = parent.restrict(AukCapRights::READ);
        assert!(parent.is_superset_of(child));
        assert!(!child.is_superset_of(AukCapRights::WRITE));
    }
}
