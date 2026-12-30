// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)

//! `RISC-V 64` low-level architecture descriptor (Wave 1 metadata contract).
//!
//! OpenSBI S-mode entry, Sv39/Sv48/Sv57 paging, PLIC/AIA, CLINT/SSTC, and SBI
//! HSM SMP bring-up are deferred to later authorized milestones.

use auk_kernel_abi::AukArchId;

use crate::hal::{
    ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_4K, GRANULE_FLAG_NOMMU,
};

/// Canonical descriptor for the unified `RISC-V 64` backend.
pub const RISCV64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AukArchId::RiscV64,
    name: "riscv64",
    default_granule: PageGranule::K4,
    supported_granules_mask: GRANULE_FLAG_4K | GRANULE_FLAG_NOMMU,
    syscall_trap: "ecall",
    primary_firmware: FirmwareKind::OpenSbi,
    paging_modes: "Sv39/Sv48/Sv57",
    interrupt_controller: "PLIC/AIA",
    strict_alignment: true,
    portable_atomic_bits: 64,
};

/// Canonical higher-half virtual base template matching `arch/riscv64/linker.ld`.
pub const RISCV64_KERNEL_VIRT_BASE: u64 = 0xFFFF_FFC0_8020_0000;

/// Default OpenSBI payload physical load address matching `arch/riscv64/linker.ld`.
pub const RISCV64_KERNEL_PHYS_BASE: u64 = 0x8020_0000;
