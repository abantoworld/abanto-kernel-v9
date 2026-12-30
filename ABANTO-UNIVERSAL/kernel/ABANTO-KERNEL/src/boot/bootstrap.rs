// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Hardware Bootstrap Orchestrator)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral kernel bootstrap sequence driving `EarlyBoot -> CoreReady`.
//!
//! Architecture entry assembly (`x86_64`, `AArch64`, `RISC-V 64`) validates
//! firmware state, populates [`AbantoBootDescriptor`], and hands control here so
//! every supported device class runs one single verified bring-up pipeline.

use abanto_kernel_abi::{AbantoBootDescriptor, AbantoMemoryKind, AbantoMemoryRegion};

use crate::boot::{validate_boot_descriptor_strict, BootHandoffError, ValidatedBootInfo};
use crate::hal::{DeviceProfileHint, PageGranule};
use crate::kernel_core::allocator::{AllocError, BumpFrameCursor};
use crate::kernel_core::memory::{validate_memory_regions, MemoryMapError, MemoryMapSummary};
use crate::kernel_core::runtime::{KernelInitStage, KernelInitTracker, KernelPanicPolicy};
use crate::kernel_core::syscall::KernelRuntime;
use crate::kernel_core::topology::{
    validate_topology, CpuNodeDescriptor, TopologyError, TopologySummary,
};

/// Errors emitted during the unified kernel bootstrap pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootstrapError {
    /// Boot descriptor violated ABI or pointer invariants.
    BootHandoff(BootHandoffError),
    /// Physical memory map failed validation.
    MemoryMap(MemoryMapError),
    /// No usable physical memory region was supplied for early frame allocation.
    NoUsableMemory,
    /// Early boot bump cursor failed initialization.
    Allocator(AllocError),
    /// Platform CPU/NUMA topology failed validation.
    Topology(TopologyError),
}

/// Complete validated kernel state produced once bootstrap reaches [`KernelInitStage::CoreReady`].
#[derive(Clone, Copy, Debug)]
pub struct BootstrappedKernel {
    /// Monotonic init tracker resting at [`KernelInitStage::CoreReady`].
    pub tracker: KernelInitTracker,
    /// Validated firmware boot descriptor metadata.
    pub boot_info: ValidatedBootInfo,
    /// Validated physical memory summary.
    pub memory_summary: MemoryMapSummary,
    /// Early zero-heap physical frame reservation cursor.
    pub frame_cursor: BumpFrameCursor,
    /// Validated CPU/NUMA topology summary.
    pub topology_summary: TopologySummary,
    /// Live Ring-0 runtime (domains, scheduler, IPC, diagnostic ring).
    pub runtime: KernelRuntime,
}

/// Executes the unified architecture-neutral bootstrap pipeline from firmware handoff to `CoreReady`.
pub fn bootstrap_kernel(
    desc: &AbantoBootDescriptor,
    memory_map: &[AbantoMemoryRegion],
    cpus: &[CpuNodeDescriptor],
    granule: PageGranule,
    device_profile: DeviceProfileHint,
    panic_policy: KernelPanicPolicy,
) -> Result<BootstrappedKernel, BootstrapError> {
    let boot_info = validate_boot_descriptor_strict(desc).map_err(BootstrapError::BootHandoff)?;
    let mut tracker = KernelInitTracker::new(boot_info.arch_id, panic_policy);
    let _ = tracker.advance_to(KernelInitStage::BootValidated);

    let memory_summary =
        validate_memory_regions(memory_map, granule).map_err(BootstrapError::MemoryMap)?;
    let _ = tracker.advance_to(KernelInitStage::MemoryMapValidated);

    // Pick the largest usable region aligned to the requested granule for early static pools.
    let mut best_region: Option<AbantoMemoryRegion> = None;
    let mut i = 0usize;
    while i < memory_map.len() {
        let r = memory_map[i];
        if r.kind == (AbantoMemoryKind::Usable as u32) {
            match best_region {
                None => best_region = Some(r),
                Some(prev) if r.byte_len > prev.byte_len => best_region = Some(r),
                Some(_) => {}
            }
        }
        i += 1;
    }
    let backing = best_region.ok_or(BootstrapError::NoUsableMemory)?;
    let frame_cursor =
        BumpFrameCursor::from_usable_region(backing, granule).map_err(BootstrapError::Allocator)?;
    let _ = tracker.advance_to(KernelInitStage::EarlyAllocatorReady);

    let topology_summary = validate_topology(cpus).map_err(BootstrapError::Topology)?;
    let _ = tracker.advance_to(KernelInitStage::TopologyValidated);

    let mut runtime = KernelRuntime::new(
        boot_info.arch,
        device_profile,
        desc.framebuffer_phys,
        desc.framebuffer_dims,
    );
    let _ = runtime.diag.write(b"ABANTO-KERNEL v9.0 bootstrap OK\n");
    let _ = tracker.advance_to(KernelInitStage::HalReady);
    let _ = tracker.advance_to(KernelInitStage::CoreReady);

    Ok(BootstrappedKernel {
        tracker,
        boot_info,
        memory_summary,
        frame_cursor,
        topology_summary,
        runtime,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_core::topology::CpuClass;
    use abanto_kernel_abi::{
        AbantoArchId, AbantoBootMode, ABANTO_BOOT_MAGIC, ABANTO_KERNEL_ABI_MAJOR, ABANTO_KERNEL_ABI_MINOR,
    };

    #[test]
    fn bootstraps_all_three_mandatory_architectures_to_core_ready() {
        let map = [
            AbantoMemoryRegion {
                phys_start: 0x0010_0000,
                byte_len: 0x0020_0000,
                kind: AbantoMemoryKind::KernelImage as u32,
                flags: 0,
            },
            AbantoMemoryRegion {
                phys_start: 0x0030_0000,
                byte_len: 0x0100_0000,
                kind: AbantoMemoryKind::Usable as u32,
                flags: 0,
            },
        ];
        let cpus = [CpuNodeDescriptor {
            logical_id: 0,
            hw_id: 0,
            numa_domain: 0,
            socket_id: 0,
            class: CpuClass::Performance,
            is_boot_cpu: true,
        }];

        for arch in [AbantoArchId::X86_64, AbantoArchId::AArch64, AbantoArchId::RiscV64] {
            let desc = AbantoBootDescriptor {
                magic: ABANTO_BOOT_MAGIC,
                abi_major: ABANTO_KERNEL_ABI_MAJOR,
                abi_minor: ABANTO_KERNEL_ABI_MINOR,
                arch_id: arch as u16,
                boot_mode: AbantoBootMode::HeadlessMode as u16,
                memory_map_ptr: 0x20_0000,
                memory_map_len: map.len() as u32,
                logical_cpu_hint: 1,
                platform_table_phys: 0x10_0000,
                framebuffer_phys: 0,
                framebuffer_dims: 0,
                reserved: 0,
            };
            let booted = bootstrap_kernel(
                &desc,
                &map,
                &cpus,
                PageGranule::K4,
                DeviceProfileHint::Generic,
                KernelPanicPolicy::EmitDiagnosticAndHalt,
            )
            .expect("bootstrap succeeds");
            assert_eq!(booted.tracker.current_stage(), KernelInitStage::CoreReady);
            assert_eq!(booted.boot_info.arch_id, arch);
            assert_eq!(booted.runtime.domains.active_count(), 1);
            assert!(booted.runtime.diag.total_written() > 0);
        }
    }
}
