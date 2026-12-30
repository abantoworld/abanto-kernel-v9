// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)

//! `x86_64` low-level architecture descriptor (Wave 1 metadata contract).
//!
//! Hardware trap entry, GDT/IDT, paging writes, xAPIC/x2APIC, and INIT-SIPI-SIPI
//! SMP bring-up are deferred to later authorized milestones.

use auk_kernel_abi::AukArchId;

use crate::hal::{ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_4K};

/// Canonical descriptor for the unified `x86_64` backend.
pub const X86_64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AukArchId::X86_64,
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
