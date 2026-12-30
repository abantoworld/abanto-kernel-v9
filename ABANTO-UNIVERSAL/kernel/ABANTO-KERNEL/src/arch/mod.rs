// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)

//! Unified architecture selector inside the single `abanto-kernel` crate.
//!
//! All three mandatory CPU architectures (`x86_64`, `AArch64`, `RISC-V 64`)
//! share one unified kernel core and one descriptor registry — zero forks.

pub mod aarch64;
pub mod riscv64;
pub mod x86_64;

use abanto_kernel_abi::AbantoArchId;

use crate::hal::ArchDescriptor;

/// All mandatory target architecture descriptors compiled into the single kernel registry.
pub const ALL_ARCH_DESCRIPTORS: [ArchDescriptor; 3] = [
    x86_64::X86_64_DESCRIPTOR,
    aarch64::AARCH64_DESCRIPTOR,
    riscv64::RISCV64_DESCRIPTOR,
];

/// Returns the descriptor matching `arch_id`.
#[inline]
pub const fn descriptor_for(arch_id: AbantoArchId) -> ArchDescriptor {
    match arch_id {
        AbantoArchId::X86_64 => x86_64::X86_64_DESCRIPTOR,
        AbantoArchId::AArch64 => aarch64::AARCH64_DESCRIPTOR,
        AbantoArchId::RiscV64 => riscv64::RISCV64_DESCRIPTOR,
    }
}

/// Active target architecture descriptor selected at compile time.
#[cfg(target_arch = "x86_64")]
pub const ACTIVE_ARCH: ArchDescriptor = x86_64::X86_64_DESCRIPTOR;

/// Active target architecture descriptor selected at compile time.
#[cfg(target_arch = "aarch64")]
pub const ACTIVE_ARCH: ArchDescriptor = aarch64::AARCH64_DESCRIPTOR;

/// Active target architecture descriptor selected at compile time.
#[cfg(target_arch = "riscv64")]
pub const ACTIVE_ARCH: ArchDescriptor = riscv64::RISCV64_DESCRIPTOR;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hal::PageGranule;

    #[test]
    fn all_three_architectures_registered_with_portable_baseline() {
        assert_eq!(ALL_ARCH_DESCRIPTORS.len(), 3);
        for desc in ALL_ARCH_DESCRIPTORS {
            assert_eq!(desc.portable_atomic_bits, 64);
            assert!(desc.supports_granule(PageGranule::K4));
        }
        assert!(aarch64::AARCH64_DESCRIPTOR.supports_granule(PageGranule::K16));
        assert!(aarch64::AARCH64_DESCRIPTOR.supports_granule(PageGranule::K64));
        assert!(riscv64::RISCV64_DESCRIPTOR.supports_granule(PageGranule::NoMmu));
        assert_eq!(descriptor_for(AbantoArchId::X86_64).syscall_trap, "syscall");
        assert_eq!(descriptor_for(AbantoArchId::AArch64).syscall_trap, "svc #0x41");
        assert_eq!(descriptor_for(AbantoArchId::RiscV64).syscall_trap, "ecall");
    }
}
