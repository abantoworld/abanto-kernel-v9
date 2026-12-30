// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (`abanto-os.aos` · AOS8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **`apm`** (ABANTO Package Manager) live hot-swap transaction controller.
//!
//! Enables atomic live replacement of `AOS8`, `AUI8`, `ADM8`, and `AEP8` slots
//! with automatic rollback to the previous verified generation if health checks fail.

/// Maximum managed live packages inside the static `apm` slot table.
pub const MAX_APM_SLOTS: usize = 32;

/// Lifecycle phase of an `apm` live hot-swap transaction.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotSwapPhase {
    /// No active upgrade; slot runs its committed generation.
    Stable = 0,
    /// Candidate artifact staged alongside the running generation.
    Staged = 1,
    /// Traffic switched to candidate; awaiting health confirmation.
    SwitchedPendingVerify = 2,
    /// Last candidate failed verification and rolled back cleanly.
    RolledBack = 3,
}

/// Errors emitted by the `apm` live hot-swap controller.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApmError {
    /// Slot table is full.
    TableFull = 1,
    /// Referenced slot identifier does not exist.
    SlotNotFound = 2,
    /// Operation violated monotonic hot-swap phase ordering.
    InvalidPhase = 3,
    /// Candidate generation did not advance past the running generation.
    NonMonotonicGeneration = 4,
}

/// Tracked hot-swap slot holding active and rollback generation metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApmSlot {
    /// Logical package slot identifier.
    pub slot_id: u32,
    /// Currently committed / active generation counter.
    pub active_gen: u64,
    /// Previous verified generation retained for instant rollback.
    pub fallback_gen: u64,
    /// Candidate generation staged during hot-swap.
    pub staged_gen: u64,
    /// Current transaction phase.
    pub phase: HotSwapPhase,
    /// Occupancy flag.
    pub occupied: bool,
}

impl ApmSlot {
    const fn empty() -> Self {
        Self {
            slot_id: 0,
            active_gen: 0,
            fallback_gen: 0,
            staged_gen: 0,
            phase: HotSwapPhase::Stable,
            occupied: false,
        }
    }
}

/// Zero-heap `apm` live hot-swap coordinator with atomic rollback.
#[derive(Clone, Copy, Debug)]
pub struct ApmHotSwapManager {
    slots: [ApmSlot; MAX_APM_SLOTS],
}

impl Default for ApmHotSwapManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Canonical `apm` package slot identifier reserved for `abantofs.adm` / `abantofs_v25.adm`.
pub const ABANTOFS_APM_SLOT_ID: u32 = 0xAF24_0001;

/// Outcome returned by an atomic integrity-and-health-gated `apm` live hot-swap.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotSwapOutcome {
    /// Candidate passed integrity and health checks and was committed live.
    Committed = 1,
    /// Candidate failed integrity or health checks and automatically rolled back.
    RolledBack = 2,
}

impl ApmHotSwapManager {
    /// Creates an empty `apm` hot-swap manager.
    pub const fn new() -> Self {
        Self {
            slots: [ApmSlot::empty(); MAX_APM_SLOTS],
        }
    }

    /// Registers an already-running package slot at `initial_gen`.
    pub fn register_slot(&mut self, slot_id: u32, initial_gen: u64) -> Result<(), ApmError> {
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_APM_SLOTS {
            if !self.slots[i].occupied && free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }
        let idx = free_idx.ok_or(ApmError::TableFull)?;
        self.slots[idx] = ApmSlot {
            slot_id,
            active_gen: initial_gen,
            fallback_gen: initial_gen,
            staged_gen: 0,
            phase: HotSwapPhase::Stable,
            occupied: true,
        };
        Ok(())
    }

    /// Stages a newer candidate generation without disrupting the running service.
    pub fn stage(&mut self, slot_id: u32, candidate_gen: u64) -> Result<(), ApmError> {
        let slot = self.find_mut(slot_id)?;
        if !matches!(slot.phase, HotSwapPhase::Stable | HotSwapPhase::RolledBack) {
            return Err(ApmError::InvalidPhase);
        }
        if candidate_gen <= slot.active_gen {
            return Err(ApmError::NonMonotonicGeneration);
        }
        slot.staged_gen = candidate_gen;
        slot.phase = HotSwapPhase::Staged;
        Ok(())
    }

    /// Performs the live pointer swap from `active_gen` to `staged_gen`.
    pub fn switch_live(&mut self, slot_id: u32) -> Result<u64, ApmError> {
        let slot = self.find_mut(slot_id)?;
        if slot.phase != HotSwapPhase::Staged {
            return Err(ApmError::InvalidPhase);
        }
        slot.fallback_gen = slot.active_gen;
        slot.active_gen = slot.staged_gen;
        slot.phase = HotSwapPhase::SwitchedPendingVerify;
        Ok(slot.active_gen)
    }

    /// Commits a switched candidate after passing health verification.
    pub fn commit(&mut self, slot_id: u32) -> Result<u64, ApmError> {
        let slot = self.find_mut(slot_id)?;
        if slot.phase != HotSwapPhase::SwitchedPendingVerify {
            return Err(ApmError::InvalidPhase);
        }
        slot.fallback_gen = slot.active_gen;
        slot.staged_gen = 0;
        slot.phase = HotSwapPhase::Stable;
        Ok(slot.active_gen)
    }

    /// Immediately rolls back a failing candidate to `fallback_gen`.
    pub fn rollback(&mut self, slot_id: u32) -> Result<u64, ApmError> {
        let slot = self.find_mut(slot_id)?;
        if slot.phase != HotSwapPhase::SwitchedPendingVerify {
            return Err(ApmError::InvalidPhase);
        }
        slot.active_gen = slot.fallback_gen;
        slot.staged_gen = 0;
        slot.phase = HotSwapPhase::RolledBack;
        Ok(slot.active_gen)
    }

    /// Runs an atomic live hot-swap (`stage` -> `switch_live` -> verify -> `commit`/`rollback`).
    ///
    /// Automatically rolls back to the previous verified generation if either
    /// `integrity_ok` (e.g., `SHA3-256` Merkle / `AEAD` verification) or `health_ok`
    /// fails during the live canary window.
    pub fn hot_swap_with_health_check(
        &mut self,
        slot_id: u32,
        candidate_gen: u64,
        integrity_ok: bool,
        health_ok: bool,
    ) -> Result<(HotSwapOutcome, u64), ApmError> {
        self.stage(slot_id, candidate_gen)?;
        let _active = self.switch_live(slot_id)?;
        if integrity_ok && health_ok {
            let committed = self.commit(slot_id)?;
            Ok((HotSwapOutcome::Committed, committed))
        } else {
            let restored = self.rollback(slot_id)?;
            Ok((HotSwapOutcome::RolledBack, restored))
        }
    }

    /// Inspects the current state of `slot_id`.
    pub fn get(&self, slot_id: u32) -> Option<ApmSlot> {
        let mut i = 0usize;
        while i < MAX_APM_SLOTS {
            if self.slots[i].occupied && self.slots[i].slot_id == slot_id {
                return Some(self.slots[i]);
            }
            i += 1;
        }
        None
    }

    fn find_mut(&mut self, slot_id: u32) -> Result<&mut ApmSlot, ApmError> {
        let mut i = 0usize;
        while i < MAX_APM_SLOTS {
            if self.slots[i].occupied && self.slots[i].slot_id == slot_id {
                return Ok(&mut self.slots[i]);
            }
            i += 1;
        }
        Err(ApmError::SlotNotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performs_live_hot_swap_commit_and_safe_rollback() {
        let mut apm = ApmHotSwapManager::new();
        assert_eq!(apm.register_slot(1, 10), Ok(()));
        assert_eq!(apm.stage(1, 11), Ok(()));
        assert_eq!(apm.switch_live(1), Ok(11));
        assert_eq!(apm.rollback(1), Ok(10));
        assert_eq!(apm.get(1).expect("slot").phase, HotSwapPhase::RolledBack);

        assert_eq!(apm.stage(1, 12), Ok(()));
        assert_eq!(apm.switch_live(1), Ok(12));
        assert_eq!(apm.commit(1), Ok(12));
        assert_eq!(apm.get(1).expect("slot").active_gen, 12);
    }

    #[test]
    fn auto_rolls_back_failing_abantofs_v25_and_commits_healthy_upgrade() {
        let mut apm = ApmHotSwapManager::new();
        assert_eq!(apm.register_slot(ABANTOFS_APM_SLOT_ID, 24), Ok(()));

        // Corrupt integrity check forces instant rollback to abantofs.adm (gen 24)
        assert_eq!(
            apm.hot_swap_with_health_check(ABANTOFS_APM_SLOT_ID, 25, false, true),
            Ok((HotSwapOutcome::RolledBack, 24))
        );
        // Failing health probe forces instant rollback to abantofs.adm (gen 24)
        assert_eq!(
            apm.hot_swap_with_health_check(ABANTOFS_APM_SLOT_ID, 25, true, false),
            Ok((HotSwapOutcome::RolledBack, 24))
        );
        // Passing both checks commits abantofs_v25.adm (gen 25)
        assert_eq!(
            apm.hot_swap_with_health_check(ABANTOFS_APM_SLOT_ID, 25, true, true),
            Ok((HotSwapOutcome::Committed, 25))
        );
        assert_eq!(
            apm.get(ABANTOFS_APM_SLOT_ID).expect("slot").phase,
            HotSwapPhase::Stable
        );
    }
}
