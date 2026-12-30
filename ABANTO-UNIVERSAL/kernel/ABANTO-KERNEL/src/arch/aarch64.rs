// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)

//! `AArch64` low-level architecture descriptor (Wave 1 metadata contract).
//!
//! EL2-to-EL1 drop, VMSAv8 page-table setup, GICv2/v3/v4, Generic Timer, and
//! PSCI SMP bring-up are deferred to later authorized milestones.

use auk_kernel_abi::AukArchId;

use crate::hal::{
    ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_16K, GRANULE_FLAG_4K, GRANULE_FLAG_64K,
};

/// Canonical descriptor for the unified `AArch64` backend.
pub const AARCH64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AukArchId::AArch64,
    name: "aarch64",
    default_granule: PageGranule::K4,
    supported_granules_mask: GRANULE_FLAG_4K | GRANULE_FLAG_16K | GRANULE_FLAG_64K,
    syscall_trap: "svc #0x41",
    primary_firmware: FirmwareKind::Uefi,
    paging_modes: "VMSAv8 4K/16K/64K",
    interrupt_controller: "GICv2/v3/v4",
    strict_alignment: true,
    portable_atomic_bits: 64,
};

/// Canonical higher-half virtual base matching `arch/aarch64/linker.ld`.
pub const AARCH64_KERNEL_VIRT_BASE: u64 = 0xFFFF_0000_4008_0000;

/// Physical load offset template matching `arch/aarch64/linker.ld`.
pub const AARCH64_KERNEL_PHYS_BASE: u64 = 0x4008_0000;
