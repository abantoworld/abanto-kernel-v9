// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (Independent Core 02 — `abanto-os.aos`)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original capability-backed ABANTO Service Manager.
//!
//! Operates completely independently from `ASUTRA-GUI` so headless servers,
//! embedded nodes, and CLI recovery sessions run with zero graphical stack.

use abanto_ipc_protocol::{AbantoCapToken, AbantoEndpointId};
use abanto_os_api::{AbantoServiceRegistration, AbantoServiceRole, ABANTO_OS_API_MAJOR};

/// Maximum concurrent registered OS services in the static registry.
pub const MAX_OS_SERVICES: usize = 32;

/// Status returned by ABANTO-OS service registry operations.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceError {
    /// Contract major version did not match `ABANTO_OS_API_MAJOR`.
    IncompatibleContract = 1,
    /// Endpoint or authority capability token was empty/invalid.
    InvalidAuthority = 2,
    /// Supplied role discriminant was not recognized.
    UnknownRole = 3,
    /// Service role is already bound by an active instance.
    RoleAlreadyBound = 4,
    /// Static service registry is full.
    RegistryFull = 5,
    /// Requested service role was not registered.
    RoleNotFound = 6,
}

/// Active lifecycle state of a registered ABANTO-OS service.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    /// Slot is free.
    Vacant = 0,
    /// Service is registered and accepting IPC requests.
    Serving = 1,
    /// Service is paused during controlled upgrade or recovery.
    Suspended = 2,
}

/// Static record held per registered ABANTO-OS service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceRecord {
    /// Original service registration envelope.
    pub reg: AbantoServiceRegistration,
    /// Current lifecycle state.
    pub state: ServiceState,
    /// Restart count recorded under fault supervision.
    pub restart_count: u32,
}

impl ServiceRecord {
    const fn empty() -> Self {
        Self {
            reg: AbantoServiceRegistration {
                role: 0,
                contract_major: 0,
                contract_minor: 0,
                reserved: 0,
                endpoint: AbantoEndpointId::NONE,
                authority_cap: AbantoCapToken::EMPTY,
            },
            state: ServiceState::Vacant,
            restart_count: 0,
        }
    }
}

/// Parses raw role discriminant into [`AbantoServiceRole`].
pub const fn parse_service_role(raw: u16) -> Result<AbantoServiceRole, ServiceError> {
    match raw {
        1 => Ok(AbantoServiceRole::ProcessService),
        2 => Ok(AbantoServiceRole::ServiceManager),
        3 => Ok(AbantoServiceRole::DeviceManager),
        4 => Ok(AbantoServiceRole::SecurityManager),
        5 => Ok(AbantoServiceRole::PowerManager),
        6 => Ok(AbantoServiceRole::NetworkManager),
        7 => Ok(AbantoServiceRole::SessionManager),
        8 => Ok(AbantoServiceRole::StorageService),
        9 => Ok(AbantoServiceRole::PackageManager),
        _ => Err(ServiceError::UnknownRole),
    }
}

/// Static, zero-heap ABANTO-OS service discovery and supervision registry.
#[derive(Clone, Copy, Debug)]
pub struct ServiceRegistry {
    records: [ServiceRecord; MAX_OS_SERVICES],
}

impl Default for ServiceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceRegistry {
    /// Creates an empty headless-first service registry.
    pub const fn new() -> Self {
        Self {
            records: [ServiceRecord::empty(); MAX_OS_SERVICES],
        }
    }

    /// Registers a verified service instance for a single logical role.
    pub fn register(&mut self, reg: AbantoServiceRegistration) -> Result<(), ServiceError> {
        let _ = parse_service_role(reg.role)?;
        if reg.contract_major != ABANTO_OS_API_MAJOR {
            return Err(ServiceError::IncompatibleContract);
        }
        if reg.reserved != 0
            || !reg.endpoint.is_valid()
            || reg.authority_cap == AbantoCapToken::EMPTY
        {
            return Err(ServiceError::InvalidAuthority);
        }
        let mut vacant_idx = None;
        let mut i = 0usize;
        while i < MAX_OS_SERVICES {
            let rec = self.records[i];
            if rec.state != ServiceState::Vacant && rec.reg.role == reg.role {
                return Err(ServiceError::RoleAlreadyBound);
            }
            if rec.state == ServiceState::Vacant && vacant_idx.is_none() {
                vacant_idx = Some(i);
            }
            i += 1;
        }
        let idx = vacant_idx.ok_or(ServiceError::RegistryFull)?;
        self.records[idx] = ServiceRecord {
            reg,
            state: ServiceState::Serving,
            restart_count: 0,
        };
        Ok(())
    }

    /// Resolves the active IPC endpoint bound to `role`.
    pub fn lookup(&self, role: AbantoServiceRole) -> Option<AbantoEndpointId> {
        let target = role as u16;
        let mut i = 0usize;
        while i < MAX_OS_SERVICES {
            let rec = self.records[i];
            if rec.state == ServiceState::Serving && rec.reg.role == target {
                return Some(rec.reg.endpoint);
            }
            i += 1;
        }
        None
    }

    /// Suspends or resumes an active service role without disrupting other services.
    pub fn set_suspended(
        &mut self,
        role: AbantoServiceRole,
        suspended: bool,
    ) -> Result<(), ServiceError> {
        let target = role as u16;
        let mut i = 0usize;
        while i < MAX_OS_SERVICES {
            if self.records[i].state != ServiceState::Vacant
                && self.records[i].reg.role == target
            {
                self.records[i].state = if suspended {
                    ServiceState::Suspended
                } else {
                    self.records[i].restart_count =
                        self.records[i].restart_count.saturating_add(1);
                    ServiceState::Serving
                };
                return Ok(());
            }
            i += 1;
        }
        Err(ServiceError::RoleNotFound)
    }

    /// Returns count of services currently in [`ServiceState::Serving`].
    pub fn serving_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < MAX_OS_SERVICES {
            if self.records[i].state == ServiceState::Serving {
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
    fn registers_resolves_and_supervises_roles_headlessly() {
        let mut registry = ServiceRegistry::new();
        let storage = AbantoServiceRegistration {
            role: AbantoServiceRole::StorageService as u16,
            contract_major: ABANTO_OS_API_MAJOR,
            contract_minor: 0,
            reserved: 0,
            endpoint: AbantoEndpointId(10),
            authority_cap: AbantoCapToken(0x1_0000_000A),
        };
        assert_eq!(registry.register(storage), Ok(()));
        assert_eq!(
            registry.register(storage),
            Err(ServiceError::RoleAlreadyBound)
        );
        assert_eq!(
            registry.lookup(AbantoServiceRole::StorageService),
            Some(AbantoEndpointId(10))
        );
        assert_eq!(
            registry.set_suspended(AbantoServiceRole::StorageService, true),
            Ok(())
        );
        assert_eq!(registry.lookup(AbantoServiceRole::StorageService), None);
        assert_eq!(
            registry.set_suspended(AbantoServiceRole::StorageService, false),
            Ok(())
        );
        assert_eq!(registry.serving_count(), 1);
    }
}
