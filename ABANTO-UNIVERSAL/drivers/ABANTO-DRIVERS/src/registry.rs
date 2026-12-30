// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (Universal Isolated Driver Framework)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original capability-isolated driver manifest validator and fault-containment registry.
//!
//! Designed strictly around ABANTO contracts (`AbantoDriverManifest`,
//! `AbantoDriverFaultReportV2`, `AbantoDriverIsolation`) so a crashing GPU, USB,
//! Audio, Network, or Storage driver is quarantined without affecting Ring-0.

use abanto_driver_api::{
    AbantoDriverFaultReportV2, AbantoDriverIsolation, AbantoDriverManifest, ABANTO_DRIVER_API_MAJOR,
};
use abanto_ipc_protocol::AbantoEndpointId;

/// Expected binary signature inside every loadable ABANTO driver header ("ABND").
pub const ABANTO_DRIVER_MAGIC: u32 = 0x4142_4E44;

/// Maximum registered isolated driver domains in the static supervisor table.
pub const MAX_DRIVERS: usize = 32;

/// Maximum consecutive automatic restarts before quarantine.
pub const DEFAULT_RESTART_BUDGET: u8 = 3;

/// Errors emitted by the driver registry and fault supervisor.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverRegistryError {
    /// Driver magic did not match `ABANTO_DRIVER_MAGIC`.
    InvalidMagic = 1,
    /// Driver API major version did not match `ABANTO_DRIVER_API_MAJOR`.
    IncompatibleApi = 2,
    /// Driver category discriminant was outside `1..=16`.
    UnknownCategory = 3,
    /// Driver isolation discriminant was invalid.
    InvalidIsolation = 4,
    /// Driver does not advertise support for any mandatory architecture bit (`0b111`).
    UnsupportedArchMask = 5,
    /// Driver endpoint handle was empty.
    InvalidEndpoint = 6,
    /// Supervisor registry has no free slots.
    RegistryFull = 7,
    /// Referenced driver endpoint was not found.
    DriverNotFound = 8,
}

/// Fault-containment state for a registered driver domain.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverHealth {
    /// Driver is running normally inside its isolated domain.
    Healthy = 0,
    /// Driver faulted and is eligible for supervised restart.
    RestartPending = 1,
    /// Driver exhausted its restart budget or violated isolation and is quarantined.
    Quarantined = 2,
}

/// Root cause recorded when the supervisor quarantines an isolated `.adm` driver.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarantineReason {
    /// Driver exhausted its automatic restart budget.
    FaultBudgetExhausted = 1,
    /// Driver attempted an unauthorized or out-of-bounds DMA transfer.
    UnauthorizedDmaAccess = 2,
    /// Driver attempted an unauthorized BAR MMIO access.
    UnauthorizedMmioAccess = 3,
    /// Driver missed its heartbeat watchdog deadline.
    HeartbeatTimeout = 4,
    /// Driver failed manifest/integrity verification during hot-swap.
    IntegrityFailure = 5,
}

/// Tracked record per isolated driver instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriverSlot {
    /// Verified driver manifest header.
    pub manifest: AbantoDriverManifest,
    /// Dedicated IPC endpoint serving driver commands.
    pub endpoint: AbantoEndpointId,
    /// Current fault-containment status.
    pub health: DriverHealth,
    /// Remaining automatic restart attempts.
    pub restart_budget: u8,
    /// Most recent 64-bit fault report (if any).
    pub last_fault: Option<AbantoDriverFaultReportV2>,
    /// True once supervisor/kernel revoked the driver's DMA window capabilities.
    pub dma_cap_revoked: bool,
    /// True once supervisor/kernel revoked the driver's MMIO BAR capabilities.
    pub mmio_cap_revoked: bool,
    /// Last monotonic tick observed from the driver heartbeat.
    pub last_heartbeat_tick: u64,
    /// Reason recorded on quarantine (if quarantined).
    pub quarantine_reason: Option<QuarantineReason>,
    /// Active hot-swap generation counter.
    pub generation: u64,
    /// Previous verified manifest preserved for instant rollback.
    pub fallback_manifest: Option<AbantoDriverManifest>,
    /// Previous verified generation preserved for instant rollback.
    pub fallback_generation: u64,
    /// Slot occupancy flag.
    pub active: bool,
}

impl DriverSlot {
    const fn empty() -> Self {
        Self {
            manifest: AbantoDriverManifest {
                magic: 0,
                api_major: 0,
                api_minor: 0,
                category: 0,
                isolation: 0,
                arch_mask: 0,
                vendor_id: 0,
                device_id: 0,
                required_caps: 0,
            },
            endpoint: AbantoEndpointId::NONE,
            health: DriverHealth::Healthy,
            restart_budget: 0,
            last_fault: None,
            dma_cap_revoked: false,
            mmio_cap_revoked: false,
            last_heartbeat_tick: 0,
            quarantine_reason: None,
            generation: 0,
            fallback_manifest: None,
            fallback_generation: 0,
            active: false,
        }
    }
}

/// Validates a loadable [`AbantoDriverManifest`] before domain spawn.
pub const fn validate_manifest(m: &AbantoDriverManifest) -> Result<(), DriverRegistryError> {
    if m.magic != ABANTO_DRIVER_MAGIC {
        return Err(DriverRegistryError::InvalidMagic);
    }
    if m.api_major != ABANTO_DRIVER_API_MAJOR {
        return Err(DriverRegistryError::IncompatibleApi);
    }
    if m.category < 1 || m.category > 16 {
        return Err(DriverRegistryError::UnknownCategory);
    }
    if m.isolation > (AbantoDriverIsolation::EarlyHalModule as u8) {
        return Err(DriverRegistryError::InvalidIsolation);
    }
    if (m.arch_mask & 0b111) == 0 {
        return Err(DriverRegistryError::UnsupportedArchMask);
    }
    Ok(())
}

/// Static, zero-heap isolated driver registry and fault supervisor.
#[derive(Clone, Copy, Debug)]
pub struct DriverRegistry {
    slots: [DriverSlot; MAX_DRIVERS],
}

impl Default for DriverRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl DriverRegistry {
    /// Creates an empty isolated driver registry.
    pub const fn new() -> Self {
        Self {
            slots: [DriverSlot::empty(); MAX_DRIVERS],
        }
    }

    /// Registers a verified driver manifest bound to `endpoint`.
    pub fn register(
        &mut self,
        manifest: AbantoDriverManifest,
        endpoint: AbantoEndpointId,
    ) -> Result<usize, DriverRegistryError> {
        validate_manifest(&manifest)?;
        if !endpoint.is_valid() {
            return Err(DriverRegistryError::InvalidEndpoint);
        }
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            if !self.slots[i].active {
                self.slots[i] = DriverSlot {
                    manifest,
                    endpoint,
                    health: DriverHealth::Healthy,
                    restart_budget: DEFAULT_RESTART_BUDGET,
                    last_fault: None,
                    dma_cap_revoked: false,
                    mmio_cap_revoked: false,
                    last_heartbeat_tick: 0,
                    quarantine_reason: None,
                    generation: 1,
                    fallback_manifest: Some(manifest),
                    fallback_generation: 1,
                    active: true,
                };
                return Ok(i);
            }
            i += 1;
        }
        Err(DriverRegistryError::RegistryFull)
    }

    /// Records a 64-bit fault report and applies automatic quarantine + capability revocation
    /// when the restart budget reaches zero.
    pub fn record_fault(
        &mut self,
        report: AbantoDriverFaultReportV2,
    ) -> Result<DriverHealth, DriverRegistryError> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == report.driver_endpoint {
                s.last_fault = Some(report);
                if s.restart_budget > 0 {
                    s.restart_budget -= 1;
                    s.health = DriverHealth::RestartPending;
                } else {
                    s.health = DriverHealth::Quarantined;
                    s.dma_cap_revoked = true;
                    s.mmio_cap_revoked = true;
                    s.quarantine_reason = Some(QuarantineReason::FaultBudgetExhausted);
                }
                return Ok(s.health);
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Immediately quarantines `endpoint` and revokes BOTH DMA and MMIO capabilities
    /// (e.g., on unauthorized memory/DMA access or integrity violation).
    pub fn quarantine_and_revoke(
        &mut self,
        endpoint: AbantoEndpointId,
        reason: QuarantineReason,
    ) -> Result<DriverHealth, DriverRegistryError> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == endpoint {
                s.health = DriverHealth::Quarantined;
                s.dma_cap_revoked = true;
                s.mmio_cap_revoked = true;
                s.quarantine_reason = Some(reason);
                return Ok(s.health);
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Records a live heartbeat tick for `endpoint`.
    pub fn record_heartbeat(
        &mut self,
        endpoint: AbantoEndpointId,
        tick_now: u64,
    ) -> Result<(), DriverRegistryError> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == endpoint {
                s.last_heartbeat_tick = tick_now;
                return Ok(());
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Scans all active driver domains and auto-quarantines (plus revokes DMA/MMIO caps for)
    /// any healthy driver whose heartbeat fell behind `max_silence_ticks`.
    pub fn enforce_heartbeat_watchdog(&mut self, tick_now: u64, max_silence_ticks: u64) -> usize {
        let mut quarantined = 0usize;
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active
                && s.health == DriverHealth::Healthy
                && tick_now.saturating_sub(s.last_heartbeat_tick) > max_silence_ticks
            {
                s.health = DriverHealth::Quarantined;
                s.dma_cap_revoked = true;
                s.mmio_cap_revoked = true;
                s.quarantine_reason = Some(QuarantineReason::HeartbeatTimeout);
                quarantined += 1;
            }
            i += 1;
        }
        quarantined
    }

    /// Live hot-swaps a registered driver slot to `new_manifest` at `new_generation`,
    /// preserving the previous manifest/generation for safe rollback and restoring clean caps.
    pub fn hot_swap_driver(
        &mut self,
        endpoint: AbantoEndpointId,
        new_manifest: AbantoDriverManifest,
        new_generation: u64,
    ) -> Result<u64, DriverRegistryError> {
        validate_manifest(&new_manifest)?;
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == endpoint {
                s.fallback_manifest = Some(s.manifest);
                s.fallback_generation = s.generation;
                s.manifest = new_manifest;
                s.generation = new_generation;
                s.health = DriverHealth::Healthy;
                s.dma_cap_revoked = false;
                s.mmio_cap_revoked = false;
                s.quarantine_reason = None;
                s.restart_budget = DEFAULT_RESTART_BUDGET;
                return Ok(s.generation);
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Rolls back a quarantined or misbehaving driver slot to its previous verified manifest.
    pub fn rollback_driver(
        &mut self,
        endpoint: AbantoEndpointId,
    ) -> Result<u32, DriverRegistryError> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == endpoint {
                let prev = s.fallback_manifest.ok_or(DriverRegistryError::DriverNotFound)?;
                s.manifest = prev;
                s.generation = s.fallback_generation;
                s.health = DriverHealth::Healthy;
                s.dma_cap_revoked = false;
                s.mmio_cap_revoked = false;
                s.quarantine_reason = None;
                s.restart_budget = DEFAULT_RESTART_BUDGET;
                return Ok(prev.device_id);
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Marks a restarted driver healthy without erasing its remaining budget.
    pub fn mark_recovered(&mut self, endpoint: AbantoEndpointId) -> Result<(), DriverRegistryError> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            let s = &mut self.slots[i];
            if s.active && s.endpoint == endpoint {
                if s.health != DriverHealth::Quarantined {
                    s.health = DriverHealth::Healthy;
                }
                return Ok(());
            }
            i += 1;
        }
        Err(DriverRegistryError::DriverNotFound)
    }

    /// Returns a copy of the tracked slot for `endpoint`, if present.
    pub fn slot_by_endpoint(&self, endpoint: AbantoEndpointId) -> Option<DriverSlot> {
        let mut i = 0usize;
        while i < MAX_DRIVERS {
            if self.slots[i].active && self.slots[i].endpoint == endpoint {
                return Some(self.slots[i]);
            }
            i += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_driver_api::AbantoDriverCategory;

    fn sample_gpu_manifest(device_id: u32) -> AbantoDriverManifest {
        AbantoDriverManifest {
            magic: ABANTO_DRIVER_MAGIC,
            api_major: ABANTO_DRIVER_API_MAJOR,
            api_minor: 1,
            category: AbantoDriverCategory::Gpu as u16,
            isolation: AbantoDriverIsolation::IsolatedDomain as u8,
            arch_mask: 0b111,
            vendor_id: 0x1AF4,
            device_id,
            required_caps: 0,
        }
    }

    #[test]
    fn validates_driver_and_quarantines_after_exhausting_restart_budget() {
        let mut reg = DriverRegistry::new();
        let ep = AbantoEndpointId(21);
        assert!(reg.register(sample_gpu_manifest(0x1050), ep).is_ok());

        let fault = AbantoDriverFaultReportV2 {
            driver_endpoint: ep,
            fault_code: 7,
            fault_flags: 0,
            fault_ip: 0xFFFF_0000_1234_5678,
            timestamp_ns: 999,
        };
        assert_eq!(reg.record_fault(fault), Ok(DriverHealth::RestartPending));
        assert_eq!(reg.record_fault(fault), Ok(DriverHealth::RestartPending));
        assert_eq!(reg.record_fault(fault), Ok(DriverHealth::RestartPending));
        assert_eq!(reg.record_fault(fault), Ok(DriverHealth::Quarantined));
        let slot = reg.slot_by_endpoint(ep).expect("slot");
        assert!(slot.dma_cap_revoked && slot.mmio_cap_revoked);
    }

    #[test]
    fn quarantines_on_dma_violation_heartbeat_timeout_and_recovers_via_rollback() {
        let mut reg = DriverRegistry::new();
        let ep = AbantoEndpointId(55);
        assert!(reg.register(sample_gpu_manifest(0x1050), ep).is_ok());

        // Hot-swap to v2 candidate then simulate unauthorized DMA violation
        assert_eq!(reg.hot_swap_driver(ep, sample_gpu_manifest(0x1051), 2), Ok(2));
        assert_eq!(
            reg.quarantine_and_revoke(ep, QuarantineReason::UnauthorizedDmaAccess),
            Ok(DriverHealth::Quarantined)
        );
        let q = reg.slot_by_endpoint(ep).expect("slot");
        assert!(q.dma_cap_revoked && q.mmio_cap_revoked);
        assert_eq!(q.quarantine_reason, Some(QuarantineReason::UnauthorizedDmaAccess));

        // Rollback restores previous healthy manifest & clears revocation flags
        assert_eq!(reg.rollback_driver(ep), Ok(0x1050));
        let ok = reg.slot_by_endpoint(ep).expect("slot");
        assert_eq!(ok.health, DriverHealth::Healthy);
        assert!(!ok.dma_cap_revoked && !ok.mmio_cap_revoked);

        // Heartbeat watchdog catches stalled driver
        assert_eq!(reg.record_heartbeat(ep, 10), Ok(()));
        assert_eq!(reg.enforce_heartbeat_watchdog(100, 50), 1);
        assert_eq!(
            reg.slot_by_endpoint(ep).expect("slot").quarantine_reason,
            Some(QuarantineReason::HeartbeatTimeout)
        );
    }
}
