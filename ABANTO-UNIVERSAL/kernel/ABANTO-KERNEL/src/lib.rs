// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Crate: abanto-kernel (Independent Core 01)
// Phase: Phase 1 — Skeleton Only
// Status: NOT IMPLEMENTED — Boot, memory, interrupts, scheduler, and IPC runtime scheduled for Phase 2.

//! `ABANTO-KERNEL` independent `#![no_std]` kernel crate root.
//!
//! Strict independence rules enforced by `tools/build/verify-phase1.py`:
//! - `#![no_std]` mandatory; `std::*` is forbidden.
//! - Zero dependency on `ABANTO-OS`, `ASUTRA-GUI`, `ABANTO-CLI`, or apps.
//! - Architecture-specific code lives strictly under `arch/{x86_64,aarch64,riscv64}/`.

#![no_std]

pub use auk_ipc_protocol::{AukCapToken, AukEndpointId, AukIpcError, AukIpcHeader};
pub use auk_kernel_abi::{
    AukArchId, AukBootDescriptor, AukBootMode, AukCapRights, AukKernelError, AukMemoryKind,
    AukMemoryRegion, AukSyscallFrame, AukSyscallId, AUK_BOOT_MAGIC, AUK_KERNEL_ABI_MAJOR,
    AUK_KERNEL_ABI_MINOR,
};

/// Minimal architecture-neutral validation helper confirming boot handoff integrity.
///
/// NOTE: Full kernel initialization (`abanto_kernel_entry`, paging, interrupts,
/// allocator, scheduler, and IPC transport) is NOT IMPLEMENTED yet (Phase 2).
pub const fn validate_boot_descriptor(desc: &AukBootDescriptor) -> Result<AukArchId, AukKernelError> {
    if desc.magic != AUK_BOOT_MAGIC {
        return Err(AukKernelError::InvalidArgument);
    }
    if desc.abi_major != AUK_KERNEL_ABI_MAJOR {
        return Err(AukKernelError::InvalidArgument);
    }
    match desc.arch_id {
        1 => Ok(AukArchId::X86_64),
        2 => Ok(AukArchId::AArch64),
        3 => Ok(AukArchId::RiscV64),
        _ => Err(AukKernelError::UnsupportedArch),
    }
}
