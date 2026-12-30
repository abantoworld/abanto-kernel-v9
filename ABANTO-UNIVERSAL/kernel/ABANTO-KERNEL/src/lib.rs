// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Independent Core 01)
// Phase: Wave 2 Kernel Core Foundation — Bootstrap, Domains, Scheduler, IPC, Syscalls, HAL Bus/DMA
// Status: ZERO-HEAP #![no_std] CORE AUTHORED — Hardware entry assembly, MMU/IDT/GIC/PLIC writes,
//         SMP bring-up, and live QEMU boot remain pending (requires Rust nightly + QEMU on PC).

//! `ABANTO-KERNEL` independent `#![no_std]` universal kernel crate root.
//!
//! Strict independence rules enforced by `tools/build/verify-phase1.py`:
//! - `#![no_std]` mandatory; `std::*` and `alloc::*` are forbidden.
//! - Zero dependency on `ABANTO-OS`, `ASUTRA-GUI`, `ABANTO-CLI`, or apps.
//! - Architecture-specific code lives strictly under `src/arch/` and `arch/{x86_64,aarch64,riscv64}/`.

#![no_std]

pub mod arch;
pub mod boot;
pub mod hal;
pub mod kernel_core;

pub use abanto_ipc_protocol::{
    AbantoCapToken, AbantoDoorbellId, AbantoEndpointId, AbantoIpcError, AbantoIpcHeader,
    AbantoSharedWindow, AbantoSpscRingDesc, LockFreeSpscIndex, ABANTO_SHMEM_FLAG_BORROWED,
    FLAG_BORROWED,
};
pub use abanto_kernel_abi::{
    pack_abi_version, unpack_abi_version, AbantoArtifact8Kind, AbantoEnvelope8, AbantoArchId,
    AbantoArtifactHeader, AbantoArtifactKind, AbantoBootDescriptor, AbantoBootMode, AbantoCapRights,
    AbantoKernelError, AbantoMemoryKind, AbantoMemoryRegion, AbantoSyscallFrame, AbantoSyscallId,
    ABANTO_BOOT_MAGIC, ABANTO_KERNEL_ABI_MAJOR, ABANTO_KERNEL_ABI_MINOR, ENVELOPE8_FORMAT_VERSION,
    ENVELOPE8_SIZE_BYTES, ENV8_ARCH_AARCH64, ENV8_ARCH_ALL, ENV8_ARCH_RISCV64, ENV8_ARCH_X86_64,
    ENV8_FLAG_DIRECT_KERNEL, ENV8_FLAG_HEADLESS_OK, ENV8_FLAG_ISOLATED_PIE, ENV8_FLAG_OS_ADAPTER,
    MAGIC_ADM8, MAGIC_AEP8, MAGIC_AKB8, MAGIC_AOS8, MAGIC_AUI8,
};

pub use arch::{descriptor_for, ACTIVE_ARCH, ALL_ARCH_DESCRIPTORS};
pub use boot::{
    bootstrap_kernel, validate_boot_descriptor_strict, verify_three_binary_launch,
    BootHandoffError, BootstrapError, BootstrappedKernel, ThreeBinaryLaunchPlan,
    ValidatedBootInfo,
};
pub use hal::bus::{arch_mask_bit, bus_record_matches, fnv1a_64, manifest_supports_arch};
pub use hal::discovery::{
    acpi_checksum_valid, classify_pcie_device, classify_usb_hid_interface, decode_pcie_mmio_bar,
    decode_xhci_portsc, parse_acpi_mcfg, parse_acpi_rsdp_xsdt, parse_fdt_header, parse_pcie_header,
    pcie_header_to_record, scan_fdt_devices, DiscoveredDeviceRecord, DiscoveredDeviceTable,
    FdtHeader, PcieEcamWindow, PcieFunctionHeader, UsbPortSpeed, XhciPortState, FDT_MAGIC,
    MAX_DISCOVERED_DEVICES,
};
pub use hal::dma::{
    revoke_domain_all, DmaWindowEntry, DmaWindowTable, MmioGrantEntry, MmioGrantTable,
    MAX_DMA_WINDOWS, MAX_MMIO_GRANTS,
};
pub use hal::{
    ArchDescriptor, ConsoleHal, CpuHal, DeviceProfileHint, FirmwareKind, InterruptHal, MemoryHal,
    PageGranule, PowerThermalHal, TimerHal,
};
pub use kernel_core::abanto_bin::{
    load_abanto_bin, tier_for_kind, ExecutionTier, LoadedAbantoBin,
};
pub use kernel_core::afs24::{
    matches_afs24_label, parse_gpt_header, scan_gpt_for_afs24, Afs24Partition, Afs24ScanError,
    ABANTO_AFS24_LABEL, GPT_HEADER_MAGIC,
};
pub use kernel_core::allocator::{
    AllocError, AllocatorState, BumpFrameCursor, KernelAllocatorContract, ALLOC_ENABLED,
    KERNEL_HEAP_FORBIDDEN,
};
pub use kernel_core::artifact::{
    parse_artifact_kind, privilege_domain_for, validate_canonical_artifact,
    ArtifactValidationError, PrivilegeDomain,
};
pub use kernel_core::diag::{DiagRing, DIAG_RING_BYTES};
pub use kernel_core::domain::{
    DomainDescriptor, DomainId, DomainKind, DomainState, DomainTable, MAX_DOMAINS,
};
pub use kernel_core::grants::{
    DoorbellSlot, FastpathDoorbellTable, PageGrantEntry, PageGrantTable, MAX_DOORBELLS,
    MAX_PAGE_GRANTS,
};
pub use kernel_core::ipc::{
    empty_envelope, IpcEndpoint, IpcRouter, IPC_QUEUE_CAPACITY, MAX_IPC_ENDPOINTS,
};
pub use kernel_core::isolation_runtime::{
    IsolationRuntime, Mode4DirectRuntime, SpawnedDomain,
};
pub use kernel_core::memory::{validate_memory_regions, MemoryMapError, MemoryMapSummary};
pub use kernel_core::paging::{
    AddressSpaceRegistry, IsolatedAddressSpace, PageMappingSpec, MAX_ADDRESS_SPACES,
    PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_KNOWN_MASK, PAGE_PERM_READ, PAGE_PERM_USER,
    PAGE_PERM_WRITE,
};
pub use kernel_core::runtime::{
    InitSequenceError, KernelInitStage, KernelInitTracker, KernelPanicPolicy, PanicRecord,
};
pub use kernel_core::scheduler::{
    Scheduler, ThreadControlBlock, ThreadId, ThreadPriority, ThreadState, DEFAULT_QUANTUM_TICKS,
    MAX_THREADS,
};
pub use kernel_core::security::{
    check_rights_attenuation, verify_token_match, CapPolicyError, CapSlotHandle, CapTableEntry,
};
pub use kernel_core::smp::{CoreWakeSlot, CoreWakeState, SmpCoordinator, MAX_SMP_CPUS};
pub use kernel_core::syscall::KernelRuntime;
pub use kernel_core::topology::{
    validate_topology, CpuClass, CpuNodeDescriptor, TopologyError, TopologySummary,
};
pub use kernel_core::vfs_dispatch::{VfsDispatch, VfsDispatchOp, VfsDispatchRequest};

/// Minimal architecture-neutral validation helper confirming boot handoff integrity.
///
/// Preserved verbatim for backward compatibility with Phase 1 callers.
/// Use [`validate_boot_descriptor_strict`] for full Wave 1 invariant checking.
pub const fn validate_boot_descriptor(desc: &AbantoBootDescriptor) -> Result<AbantoArchId, AbantoKernelError> {
    if desc.magic != ABANTO_BOOT_MAGIC {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if desc.abi_major != ABANTO_KERNEL_ABI_MAJOR {
        return Err(AbantoKernelError::InvalidArgument);
    }
    match desc.arch_id {
        1 => Ok(AbantoArchId::X86_64),
        2 => Ok(AbantoArchId::AArch64),
        3 => Ok(AbantoArchId::RiscV64),
        _ => Err(AbantoKernelError::UnsupportedArch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_validate_boot_descriptor_remains_compatible() {
        let desc = AbantoBootDescriptor {
            magic: ABANTO_BOOT_MAGIC,
            abi_major: ABANTO_KERNEL_ABI_MAJOR,
            abi_minor: ABANTO_KERNEL_ABI_MINOR,
            arch_id: AbantoArchId::X86_64 as u16,
            boot_mode: AbantoBootMode::MinimalKernel as u16,
            memory_map_ptr: 0x1000,
            memory_map_len: 1,
            logical_cpu_hint: 1,
            platform_table_phys: 0,
            framebuffer_phys: 0,
            framebuffer_dims: 0,
            reserved: 0,
        };
        assert_eq!(validate_boot_descriptor(&desc), Ok(AbantoArchId::X86_64));
        assert_eq!(ACTIVE_ARCH.portable_atomic_bits, 64);
    }
}
