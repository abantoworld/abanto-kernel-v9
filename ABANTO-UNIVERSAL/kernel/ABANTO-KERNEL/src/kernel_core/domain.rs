// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Kernel Core — Protection Domains)
// Environment: #![no_std], zero unsafe, zero alloc

//! Fixed-capacity, capability-isolated Ring-3 protection domain table.
//!
//! Enforces strict independence across:
//! - `abanto-os.aos` (`DomainKind::OsCore`)
//! - `asutra-gui.aui` (`DomainKind::GuiEngine`) — supports Mode 3 and Mode 4 (Direct Kernel)
//! - Isolated driver domains (`DomainKind::Driver`)
//! - Independent application / CLI domains (`DomainKind::Application`)

use abanto_ipc_protocol::AbantoEndpointId;
use abanto_kernel_abi::{AbantoCapRights, AbantoKernelError};

/// Maximum concurrent protection domains tracked inside the static Ring-0 table.
pub const MAX_DOMAINS: usize = 32;

/// Unique opaque identifier assigned to a live protection domain.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DomainId(pub u32);

impl DomainId {
    /// Reserved Ring-0 kernel domain identifier.
    pub const KERNEL: Self = Self(0);
}

/// Architectural role of a protection domain.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainKind {
    /// Ring-0 universal kernel (`abanto-kernel.akb`).
    Kernel = 0,
    /// Independent Ring-3 operating system (`abanto-os.aos`).
    OsCore = 1,
    /// Independent Ring-3 graphical engine (`asutra-gui.aui`).
    GuiEngine = 2,
    /// Isolated hardware driver domain (`ABANTO-DRIVERS`).
    Driver = 3,
    /// Independent CLI shell or user application domain.
    Application = 4,
}

/// Lifecycle state of a protection domain slot.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainState {
    /// Slot is free for reuse.
    Unused = 0,
    /// Domain is active and permitted to execute threads and issue syscalls.
    Active = 1,
    /// Domain faulted and is awaiting supervisor inspection/restart.
    Faulted = 2,
    /// Domain is shutting down and releasing leases/resources.
    Terminated = 3,
}

/// Metadata stored per protection domain (zero heap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomainDescriptor {
    /// Live domain identifier (valid when `state != DomainState::Unused`).
    pub id: DomainId,
    /// Monotonic generation protecting against stale slot references.
    pub generation: u32,
    /// Architectural classification.
    pub kind: DomainKind,
    /// Current lifecycle state.
    pub state: DomainState,
    /// Owning parent domain that may supervise or destroy this domain.
    pub parent: DomainId,
    /// Effective capability rights mask granted to this domain.
    pub rights: AbantoCapRights,
    /// Optional IPC endpoint notified on unrecoverable domain fault.
    pub fault_endpoint: AbantoEndpointId,
    /// Optional primary service IPC endpoint owned by this domain.
    pub primary_endpoint: AbantoEndpointId,
}

impl DomainDescriptor {
    const fn empty() -> Self {
        Self {
            id: DomainId(0),
            generation: 0,
            kind: DomainKind::Application,
            state: DomainState::Unused,
            parent: DomainId::KERNEL,
            rights: AbantoCapRights(0),
            fault_endpoint: AbantoEndpointId::NONE,
            primary_endpoint: AbantoEndpointId::NONE,
        }
    }
}

/// Fixed-size Ring-0 protection domain registry with exclusive lease tracking.
#[derive(Clone, Copy, Debug)]
pub struct DomainTable {
    slots: [DomainDescriptor; MAX_DOMAINS],
    next_generation: u32,
    display_owner: Option<DomainId>,
    input_owner: Option<DomainId>,
}

impl Default for DomainTable {
    fn default() -> Self {
        Self::new()
    }
}

impl DomainTable {
    /// Creates a new domain table pre-populated with `DomainId::KERNEL` in slot 0.
    pub const fn new() -> Self {
        let mut slots = [DomainDescriptor::empty(); MAX_DOMAINS];
        slots[0] = DomainDescriptor {
            id: DomainId::KERNEL,
            generation: 1,
            kind: DomainKind::Kernel,
            state: DomainState::Active,
            parent: DomainId::KERNEL,
            rights: AbantoCapRights(u64::MAX),
            fault_endpoint: AbantoEndpointId::NONE,
            primary_endpoint: AbantoEndpointId::NONE,
        };
        Self {
            slots,
            next_generation: 2,
            display_owner: None,
            input_owner: None,
        }
    }

    /// Returns a copy of the descriptor for `id` if active or faulted.
    pub fn get(&self, id: DomainId) -> Option<DomainDescriptor> {
        let idx = id.0 as usize;
        if idx >= MAX_DOMAINS {
            return None;
        }
        let d = self.slots[idx];
        if d.state == DomainState::Unused {
            None
        } else {
            Some(d)
        }
    }

    /// Returns the number of currently active domains (including `DomainId::KERNEL`).
    pub fn active_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < MAX_DOMAINS {
            if self.slots[i].state == DomainState::Active {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Creates a new capability-attenuated protection domain under `parent`.
    pub fn create_domain(
        &mut self,
        parent: DomainId,
        kind: DomainKind,
        requested_rights: AbantoCapRights,
    ) -> Result<DomainId, AbantoKernelError> {
        let parent_desc = self.get(parent).ok_or(AbantoKernelError::NotFound)?;
        if parent_desc.state != DomainState::Active {
            return Err(AbantoKernelError::InvalidState);
        }
        if !parent_desc.rights.is_superset_of(AbantoCapRights::DOMAIN_SPAWN) {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if !parent_desc.rights.is_superset_of(requested_rights) {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if matches!(kind, DomainKind::Kernel) {
            return Err(AbantoKernelError::InvalidArgument);
        }

        let mut slot_idx = None;
        let mut i = 1usize;
        while i < MAX_DOMAINS {
            if matches!(
                self.slots[i].state,
                DomainState::Unused | DomainState::Terminated
            ) {
                slot_idx = Some(i);
                break;
            }
            i += 1;
        }
        let idx = slot_idx.ok_or(AbantoKernelError::OutOfMemory)?;
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let id = DomainId(idx as u32);
        self.slots[idx] = DomainDescriptor {
            id,
            generation,
            kind,
            state: DomainState::Active,
            parent,
            rights: requested_rights,
            fault_endpoint: AbantoEndpointId::NONE,
            primary_endpoint: AbantoEndpointId::NONE,
        };
        Ok(id)
    }

    /// Binds an IPC fault notification endpoint to a domain owned by `caller`.
    pub fn bind_fault_endpoint(
        &mut self,
        caller: DomainId,
        target: DomainId,
        endpoint: AbantoEndpointId,
    ) -> Result<(), AbantoKernelError> {
        if !endpoint.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let caller_desc = self.get(caller).ok_or(AbantoKernelError::NotFound)?;
        if caller_desc.state != DomainState::Active {
            return Err(AbantoKernelError::InvalidState);
        }
        let idx = target.0 as usize;
        if idx == 0 || idx >= MAX_DOMAINS {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let slot = &mut self.slots[idx];
        if slot.state == DomainState::Unused {
            return Err(AbantoKernelError::NotFound);
        }
        if slot.parent != caller && caller != DomainId::KERNEL {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        slot.fault_endpoint = endpoint;
        Ok(())
    }

    /// Claims the exclusive single-owner scanout lease (`DISPLAY_OWN`).
    pub fn acquire_display_lease(&mut self, caller: DomainId) -> Result<(), AbantoKernelError> {
        let desc = self.get(caller).ok_or(AbantoKernelError::NotFound)?;
        if desc.state != DomainState::Active {
            return Err(AbantoKernelError::InvalidState);
        }
        if !desc.rights.is_superset_of(AbantoCapRights::DISPLAY_OWN) {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        match self.display_owner {
            None => {
                self.display_owner = Some(caller);
                Ok(())
            }
            Some(owner) if owner == caller => Ok(()),
            Some(_) => Err(AbantoKernelError::LeaseHeld),
        }
    }

    /// Releases the exclusive scanout lease if held by `caller` (or kernel).
    pub fn release_display_lease(&mut self, caller: DomainId) -> Result<(), AbantoKernelError> {
        match self.display_owner {
            Some(owner) if owner == caller || caller == DomainId::KERNEL => {
                self.display_owner = None;
                Ok(())
            }
            Some(_) => Err(AbantoKernelError::CapabilityDenied),
            None => Ok(()),
        }
    }

    /// Claims the exclusive primary HID input focus lease (`INPUT_OWN`).
    pub fn acquire_input_lease(&mut self, caller: DomainId) -> Result<(), AbantoKernelError> {
        let desc = self.get(caller).ok_or(AbantoKernelError::NotFound)?;
        if desc.state != DomainState::Active {
            return Err(AbantoKernelError::InvalidState);
        }
        if !desc.rights.is_superset_of(AbantoCapRights::INPUT_OWN) {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        match self.input_owner {
            None => {
                self.input_owner = Some(caller);
                Ok(())
            }
            Some(owner) if owner == caller => Ok(()),
            Some(_) => Err(AbantoKernelError::LeaseHeld),
        }
    }

    /// Returns the current holder of the exclusive display scanout lease, if any.
    #[inline]
    pub const fn display_owner(&self) -> Option<DomainId> {
        self.display_owner
    }

    /// Returns the current holder of the exclusive input focus lease, if any.
    #[inline]
    pub const fn input_owner(&self) -> Option<DomainId> {
        self.input_owner
    }

    /// Terminates a domain and automatically releases any exclusive leases it held.
    ///
    /// Guarantees that a crashing or exiting `ASUTRA-GUI` domain never locks
    /// `ABANTO-KERNEL` or `ABANTO-OS` out of display/input recovery.
    pub fn destroy_domain(
        &mut self,
        caller: DomainId,
        target: DomainId,
    ) -> Result<(), AbantoKernelError> {
        let idx = target.0 as usize;
        if idx == 0 || idx >= MAX_DOMAINS {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let target_desc = self.get(target).ok_or(AbantoKernelError::NotFound)?;
        if caller != DomainId::KERNEL && target_desc.parent != caller && target != caller {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if self.display_owner == Some(target) {
            self.display_owner = None;
        }
        if self.input_owner == Some(target) {
            self.input_owner = None;
        }
        self.slots[idx].state = DomainState::Terminated;
        self.slots[idx].rights = AbantoCapRights(0);
        self.slots[idx].fault_endpoint = AbantoEndpointId::NONE;
        self.slots[idx].primary_endpoint = AbantoEndpointId::NONE;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_capability_bounds_and_exclusive_display_lease() {
        let mut table = DomainTable::new();
        assert_eq!(table.active_count(), 1);

        let os_rights = AbantoCapRights(
            AbantoCapRights::DOMAIN_SPAWN.0
                | AbantoCapRights::IPC_SEND.0
                | AbantoCapRights::IPC_RECV.0
                | AbantoCapRights::DISPLAY_OWN.0,
        );
        let os_id = table
            .create_domain(DomainId::KERNEL, DomainKind::OsCore, os_rights)
            .expect("os domain created");

        let gui_rights = AbantoCapRights(AbantoCapRights::DISPLAY_OWN.0 | AbantoCapRights::IPC_SEND.0);
        let gui_id = table
            .create_domain(os_id, DomainKind::GuiEngine, gui_rights)
            .expect("gui domain created");

        // Escalation attempt must fail.
        assert_eq!(
            table.create_domain(gui_id, DomainKind::Application, AbantoCapRights::POWER_CTRL),
            Err(AbantoKernelError::CapabilityDenied)
        );

        // Exclusive display lease prevents second owner until released/destroyed.
        assert_eq!(table.acquire_display_lease(gui_id), Ok(()));
        assert_eq!(
            table.acquire_display_lease(os_id),
            Err(AbantoKernelError::LeaseHeld)
        );

        // Destroying GUI auto-releases display lease so OS/recovery can reclaim it.
        assert_eq!(table.destroy_domain(os_id, gui_id), Ok(()));
        assert_eq!(table.display_owner(), None);
        assert_eq!(table.acquire_display_lease(os_id), Ok(()));
    }
}
