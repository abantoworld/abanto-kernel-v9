// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Independent Core 01)
// Phase: Wave 1 Kernel Core — Milestone 1 (HAL Boundary, Core Validators, Boot Handoff, Arch Registry)
// Status: PARTIAL FOUNDATION — Hardware entry assembly, MMU/IDT/GIC/PLIC writes, SMP, scheduler,
//         and IPC transport runtime are NOT IMPLEMENTED yet.

//! `ABANTO-KERNEL` independent `#![no_std]` universal kernel crate root.
//!
//! Strict independence rules enforced by `tools/build/verify-phase1.py`:
//! - `#![no_std]` mandatory; `std::*` is forbidden.
//! - Zero dependency on `ABANTO-OS`, `ASUTRA-GUI`, `ABANTO-CLI`, or apps.
//! - Architecture-specific code lives strictly under `src/arch/` and `arch/{x86_64,aarch64,riscv64}/`.

#![no_std]

pub mod arch;
pub mod boot;
pub mod hal;
pub mod kernel_core;

pub use auk_ipc_protocol::{AukCapToken, AukEndpointId, AukIpcError, AukIpcHeader};
pub use auk_kernel_abi::{
    AukArchId, AukArtifactHeader, AukArtifactKind, AukBootDescriptor, AukBootMode, AukCapRights,
    AukKernelError, AukMemoryKind, AukMemoryRegion, AukSyscallFrame, AukSyscallId,
    AUK_BOOT_MAGIC, AUK_KERNEL_ABI_MAJOR, AUK_KERNEL_ABI_MINOR,
};

pub use arch::{descriptor_for, ACTIVE_ARCH, ALL_ARCH_DESCRIPTORS};
pub use boot::{validate_boot_descriptor_strict, BootHandoffError, ValidatedBootInfo};
pub use hal::{
    ArchDescriptor, ConsoleHal, CpuHal, DeviceProfileHint, FirmwareKind, InterruptHal, MemoryHal,
    PageGranule, PowerThermalHal, TimerHal,
};
pub use kernel_core::allocator::{
    AllocError, AllocatorState, BumpFrameCursor, KernelAllocatorContract, ALLOC_ENABLED,
    KERNEL_HEAP_FORBIDDEN,
};
pub use kernel_core::artifact::{
    parse_artifact_kind, privilege_domain_for, validate_canonical_artifact,
    ArtifactValidationError, PrivilegeDomain,
};
pub use kernel_core::memory::{validate_memory_regions, MemoryMapError, MemoryMapSummary};
pub use kernel_core::runtime::{
    InitSequenceError, KernelInitStage, KernelInitTracker, KernelPanicPolicy, PanicRecord,
};
pub use kernel_core::security::{
    check_rights_attenuation, verify_token_match, CapPolicyError, CapSlotHandle, CapTableEntry,
};
pub use kernel_core::topology::{
    validate_topology, CpuClass, CpuNodeDescriptor, TopologyError, TopologySummary,
};

/// Minimal architecture-neutral validation helper confirming boot handoff integrity.
///
/// Preserved verbatim for backward compatibility with Phase 1 callers.
/// Use [`validate_boot_descriptor_strict`] for full Wave 1 invariant checking.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_validate_boot_descriptor_remains_compatible() {
        let desc = AukBootDescriptor {
            magic: AUK_BOOT_MAGIC,
            abi_major: AUK_KERNEL_ABI_MAJOR,
            abi_minor: AUK_KERNEL_ABI_MINOR,
            arch_id: AukArchId::X86_64 as u16,
            boot_mode: AukBootMode::MinimalKernel as u16,
            memory_map_ptr: 0x1000,
            memory_map_len: 1,
            logical_cpu_hint: 1,
            platform_table_phys: 0,
            framebuffer_phys: 0,
            framebuffer_dims: 0,
            reserved: 0,
        };
        assert_eq!(validate_boot_descriptor(&desc), Ok(AukArchId::X86_64));
        assert_eq!(ACTIVE_ARCH.portable_atomic_bits, 64);
    }
}
