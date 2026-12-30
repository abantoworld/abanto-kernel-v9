// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral SMP secondary-core wakeup state machine.
//!
//! Coordinates secondary core startup identically across:
//! - `x86_64` (INIT-SIPI-SIPI trampoline handoff)
//! - `AArch64` (`PSCI CPU_ON` handoff)
//! - `RISC-V 64` (OpenSBI HSM `hart_start` handoff)

use abanto_kernel_abi::AbantoKernelError;

use crate::kernel_core::topology::{CpuClass, CpuNodeDescriptor};

/// Maximum logical cores tracked by the static SMP wakeup coordinator.
pub const MAX_SMP_CPUS: usize = 64;

/// Monotonic bring-up lifecycle for each logical CPU core.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreWakeState {
    /// Slot unused.
    Absent = 0,
    /// Discovered in platform tables; awaiting wakeup signal.
    Offline = 1,
    /// Wakeup signal issued (`SIPI` / `PSCI CPU_ON` / `SBI hart_start`).
    Signaled = 2,
    /// Core entered `abanto_kernel` secondary trampoline and checked in.
    Online = 3,
    /// Wakeup timed out or firmware reported failure.
    Failed = 4,
}

/// Static wakeup slot per discovered logical processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreWakeSlot {
    /// Zero-based logical processor identifier.
    pub logical_id: u32,
    /// Hardware affinity ID (`APIC ID`, `MPIDR`, or `hartid`).
    pub hw_id: u64,
    /// Heterogeneous core class hint.
    pub class: CpuClass,
    /// Bring-up state.
    pub state: CoreWakeState,
    /// True for the primary boot core (already online at entry).
    pub is_boot_cpu: bool,
}

impl CoreWakeSlot {
    const fn empty() -> Self {
        Self {
            logical_id: 0,
            hw_id: 0,
            class: CpuClass::Standard,
            state: CoreWakeState::Absent,
            is_boot_cpu: false,
        }
    }
}

/// Zero-heap SMP wakeup coordinator tracking boot and secondary cores.
#[derive(Clone, Copy, Debug)]
pub struct SmpCoordinator {
    slots: [CoreWakeSlot; MAX_SMP_CPUS],
    total_present: usize,
}

impl Default for SmpCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl SmpCoordinator {
    /// Creates an empty SMP coordinator before topology ingestion.
    pub const fn new() -> Self {
        Self {
            slots: [CoreWakeSlot::empty(); MAX_SMP_CPUS],
            total_present: 0,
        }
    }

    /// Loads validated CPU topology descriptors; marks boot CPU immediately `Online`.
    pub fn init_from_topology(&mut self, nodes: &[CpuNodeDescriptor]) -> Result<usize, AbantoKernelError> {
        if nodes.is_empty() || nodes.len() > MAX_SMP_CPUS {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut i = 0usize;
        while i < nodes.len() {
            let n = nodes[i];
            self.slots[i] = CoreWakeSlot {
                logical_id: n.logical_id,
                hw_id: n.hw_id,
                class: n.class,
                state: if n.is_boot_cpu {
                    CoreWakeState::Online
                } else {
                    CoreWakeState::Offline
                },
                is_boot_cpu: n.is_boot_cpu,
            };
            i += 1;
        }
        self.total_present = nodes.len();
        Ok(self.total_present)
    }

    /// Transitions an `Offline` secondary core into `Signaled` and returns its `hw_id`.
    pub fn signal_wakeup(&mut self, logical_id: u32) -> Result<u64, AbantoKernelError> {
        let mut i = 0usize;
        while i < self.total_present {
            let s = &mut self.slots[i];
            if s.logical_id == logical_id {
                if s.state != CoreWakeState::Offline {
                    return Err(AbantoKernelError::InvalidState);
                }
                s.state = CoreWakeState::Signaled;
                return Ok(s.hw_id);
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Confirms secondary core check-in after completing early trampoline init.
    pub fn mark_online(&mut self, logical_id: u32) -> Result<(), AbantoKernelError> {
        let mut i = 0usize;
        while i < self.total_present {
            let s = &mut self.slots[i];
            if s.logical_id == logical_id {
                if s.state != CoreWakeState::Signaled {
                    return Err(AbantoKernelError::InvalidState);
                }
                s.state = CoreWakeState::Online;
                return Ok(());
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Records a wakeup failure/timeout for a signaled secondary core.
    pub fn mark_failed(&mut self, logical_id: u32) -> Result<(), AbantoKernelError> {
        let mut i = 0usize;
        while i < self.total_present {
            let s = &mut self.slots[i];
            if s.logical_id == logical_id {
                if s.state != CoreWakeState::Signaled {
                    return Err(AbantoKernelError::InvalidState);
                }
                s.state = CoreWakeState::Failed;
                return Ok(());
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Counts how many cores have checked in as [`CoreWakeState::Online`].
    pub fn online_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < self.total_present {
            if self.slots[i].state == CoreWakeState::Online {
                count += 1;
            }
            i += 1;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brings_up_secondary_cores_monotonically() {
        let cpus = [
            CpuNodeDescriptor {
                logical_id: 0,
                hw_id: 0,
                numa_domain: 0,
                socket_id: 0,
                class: CpuClass::Performance,
                is_boot_cpu: true,
            },
            CpuNodeDescriptor {
                logical_id: 1,
                hw_id: 2,
                numa_domain: 0,
                socket_id: 0,
                class: CpuClass::Efficiency,
                is_boot_cpu: false,
            },
        ];
        let mut smp = SmpCoordinator::new();
        assert_eq!(smp.init_from_topology(&cpus), Ok(2));
        assert_eq!(smp.online_count(), 1);
        assert_eq!(smp.signal_wakeup(1), Ok(2));
        assert_eq!(smp.mark_online(1), Ok(()));
        assert_eq!(smp.online_count(), 2);
    }
}
