// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — no_std Runtime & Panic Policy)
// Environment: #![no_std], zero unsafe, zero alloc

//! Explicit `#![no_std]` kernel initialization sequence and panic policy contract.
//!
//! Note on `#[panic_handler]`:
//! `abanto-kernel` is currently a `#![no_std]` library crate verified on both
//! bare-metal targets (`-Z build-std=core,compiler_builtins`) and host unit
//! tests (`cargo test`). The global `#[panic_handler]` belongs inside the final
//! bare-metal binary entry crate/target (`abanto_kernel_entry`, scheduled for
//! Wave 2 / Phase 2) so unit tests and downstream crates never collide on the
//! `panic_impl` lang item.

use abanto_kernel_abi::AbantoArchId;

/// Strict monotonic initialization stages for the unified Kernel Core.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KernelInitStage {
    /// Raw firmware handoff before any descriptor validation.
    EarlyBoot = 0,
    /// `AbantoBootDescriptor` validated against v1.0 invariants.
    BootValidated = 1,
    /// Physical memory map validated with active [`crate::hal::PageGranule`].
    MemoryMapValidated = 2,
    /// Early physical frame bump cursor initialized from validated memory.
    EarlyAllocatorReady = 3,
    /// Platform CPU/NUMA topology validated.
    TopologyValidated = 4,
    /// Architecture HAL (`CpuHal`, `InterruptHal`, `TimerHal`, `ConsoleHal`) bound.
    HalReady = 5,
    /// Kernel Core ready to hand off to configured operating mode (Wave 2+).
    CoreReady = 6,
}

/// Errors emitted when kernel initialization transitions violate ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitSequenceError {
    /// Requested stage skipped a required predecessor or moved backward.
    OutOfOrderTransition,
}

/// Policy defining how a bare-metal `#[panic_handler]` must react in `#![no_std]`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelPanicPolicy {
    /// Immediately halt the panicking CPU core (minimal IoT / early boot).
    HaltCurrentCpu = 0,
    /// Emit a bounded `#![no_std]` diagnostic record then halt all CPUs.
    EmitDiagnosticAndHalt = 1,
    /// Trap to recovery console / watchdog reset when configured (future phase).
    RecoveryReset = 2,
}

/// Fixed-size, heap-free diagnostic descriptor produced on kernel panic paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanicRecord {
    /// Architecture where the panic originated.
    pub arch_id: AbantoArchId,
    /// Active kernel initialization stage when the panic occurred.
    pub stage: KernelInitStage,
    /// Policy requested by the active platform profile.
    pub policy: KernelPanicPolicy,
    /// Source line number when reported by `core::panic::PanicInfo`.
    pub line: u32,
    /// Source column number when reported by `core::panic::PanicInfo`.
    pub column: u32,
}

/// Monotonic runtime initialization state tracker (zero global mutable statics).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelInitTracker {
    stage: KernelInitStage,
    arch_id: AbantoArchId,
    panic_policy: KernelPanicPolicy,
}

impl KernelInitTracker {
    /// Starts tracking a fresh boot sequence at [`KernelInitStage::EarlyBoot`].
    pub const fn new(arch_id: AbantoArchId, panic_policy: KernelPanicPolicy) -> Self {
        Self {
            stage: KernelInitStage::EarlyBoot,
            arch_id,
            panic_policy,
        }
    }

    /// Returns the current completed initialization stage.
    #[inline]
    pub const fn current_stage(&self) -> KernelInitStage {
        self.stage
    }

    /// Advances strictly one stage forward; rejects skips or rollbacks.
    pub fn advance_to(&mut self, next: KernelInitStage) -> Result<KernelInitStage, InitSequenceError> {
        if (next as u8) != (self.stage as u8) + 1 {
            return Err(InitSequenceError::OutOfOrderTransition);
        }
        self.stage = next;
        Ok(self.stage)
    }

    /// Builds a heap-free [`PanicRecord`] capturing the current stage and policy.
    #[inline]
    pub const fn panic_record(&self, line: u32, column: u32) -> PanicRecord {
        PanicRecord {
            arch_id: self.arch_id,
            stage: self.stage,
            policy: self.panic_policy,
            line,
            column,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_strict_monotonic_init_sequence() {
        let mut tracker =
            KernelInitTracker::new(AbantoArchId::RiscV64, KernelPanicPolicy::EmitDiagnosticAndHalt);
        assert_eq!(tracker.current_stage(), KernelInitStage::EarlyBoot);
        assert_eq!(
            tracker.advance_to(KernelInitStage::MemoryMapValidated),
            Err(InitSequenceError::OutOfOrderTransition)
        );
        assert_eq!(
            tracker.advance_to(KernelInitStage::BootValidated),
            Ok(KernelInitStage::BootValidated)
        );
        assert_eq!(
            tracker.advance_to(KernelInitStage::EarlyBoot),
            Err(InitSequenceError::OutOfOrderTransition)
        );
        let rec = tracker.panic_record(42, 7);
        assert_eq!(rec.arch_id, AbantoArchId::RiscV64);
        assert_eq!(rec.stage, KernelInitStage::BootValidated);
        assert_eq!(rec.policy, KernelPanicPolicy::EmitDiagnosticAndHalt);
        assert_eq!((rec.line, rec.column), (42, 7));
    }
}
