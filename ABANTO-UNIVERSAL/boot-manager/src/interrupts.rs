// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer)
// Environment: #![no_std], zero unsafe, zero alloc

//! Early interrupt-controller discovery and bootstrap masking plan
//! (`xAPIC/x2APIC` on `x86_64`, `GICv2/v3/v4` on `AArch64`, `PLIC/AIA` on `RISC-V 64`).

use abanto_kernel_abi::{AbantoArchId, AbantoKernelError};

/// Hardware interrupt controller family configured before kernel entry.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptControllerKind {
    /// `x86_64` local/IO APIC (`xAPIC` MMIO or `x2APIC` MSR mode).
    XApic = 1,
    /// `AArch64` Generic Interrupt Controller (`GICv2` / `GICv3` / `GICv4`).
    Gic = 2,
    /// `RISC-V 64` Platform-Level Interrupt Controller (`PLIC` / `AIA`).
    Plic = 3,
}

/// Verified early interrupt-controller configuration handed off at boot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterruptBootstrapPlan {
    /// Controller family matching the boot ISA.
    pub kind: InterruptControllerKind,
    /// Physical base address of the distributor / local APIC MMIO aperture.
    pub controller_phys_base: u64,
    /// Secondary MMIO base (e.g., GIC CPU/redistributor or PLIC context block; `0` if unused).
    pub secondary_phys_base: u64,
    /// Maximum number of hardware IRQ lines exposed by platform firmware.
    pub max_irq_lines: u32,
    /// True when local core interrupts are masked cleanly prior to `abanto_kernel_entry`.
    pub interrupts_masked_on_entry: bool,
}

/// Returns the expected [`InterruptControllerKind`] for `arch`.
#[inline]
pub const fn interrupt_controller_for(arch: AbantoArchId) -> InterruptControllerKind {
    match arch {
        AbantoArchId::X86_64 => InterruptControllerKind::XApic,
        AbantoArchId::AArch64 => InterruptControllerKind::Gic,
        AbantoArchId::RiscV64 => InterruptControllerKind::Plic,
    }
}

/// Validates firmware-discovered interrupt-controller MMIO bases and entry masking rules.
pub const fn validate_interrupt_plan(
    arch: AbantoArchId,
    controller_phys_base: u64,
    secondary_phys_base: u64,
    max_irq_lines: u32,
    interrupts_masked_on_entry: bool,
) -> Result<InterruptBootstrapPlan, AbantoKernelError> {
    if !interrupts_masked_on_entry {
        return Err(AbantoKernelError::InvalidState);
    }
    if controller_phys_base == 0 || max_irq_lines == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if (controller_phys_base & 0xFFF) != 0 || (secondary_phys_base & 0xFFF) != 0 {
        return Err(AbantoKernelError::GranuleMismatch);
    }
    Ok(InterruptBootstrapPlan {
        kind: interrupt_controller_for(arch),
        controller_phys_base,
        secondary_phys_base,
        max_irq_lines,
        interrupts_masked_on_entry,
    })
}
