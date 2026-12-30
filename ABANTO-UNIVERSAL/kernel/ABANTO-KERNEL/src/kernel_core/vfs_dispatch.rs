// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **`VfsDispatch`** capability-gated namespace broker router.
//!
//! Routes storage and service-portal requests exclusively to registered
//! ABANTO-AFS24 / `AOS8` storage endpoints without embedding filesystem policy
//! inside Ring-0 or copying any foreign OS VFS interface.

use abanto_ipc_protocol::AbantoEndpointId;
use abanto_kernel_abi::{AbantoCapRights, AbantoKernelError};

use crate::kernel_core::domain::DomainId;

/// Original namespace operations routed by [`VfsDispatch`].
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfsDispatchOp {
    /// Inspect metadata for an AFS24 object identifier.
    InspectNode = 1,
    /// Read bounded bytes from an authorized `DataStream`.
    ReadStream = 2,
    /// Write bounded bytes to a mutable `DataStream`.
    WriteStream = 3,
    /// Enumerate entries inside a `Catalog`.
    ListCatalog = 4,
    /// Create or seal an immutable `SnapshotAnchor`.
    CommitSnapshot = 5,
}

/// Bounded dispatch envelope sent through [`VfsDispatch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VfsDispatchRequest {
    /// Calling protection domain (`ADM8`/`AEP8`/`AOS8`/`AUI8`).
    pub caller: DomainId,
    /// Requested namespace operation.
    pub op: VfsDispatchOp,
    /// Target AFS24 object identifier.
    pub node_id: u64,
    /// Byte offset inside the stream (0 for metadata/snapshot ops).
    pub offset: u64,
    /// Requested byte transfer length.
    pub length: u32,
}

/// Fixed-size zero-heap `VfsDispatch` router supporting zero-downtime live endpoint hot-swap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VfsDispatch {
    storage_endpoint: AbantoEndpointId,
    fallback_endpoint: AbantoEndpointId,
    active_generation: u64,
    fallback_generation: u64,
    swap_pending: bool,
    swap_count: u64,
    rollback_count: u64,
    dispatched_count: u64,
}

impl Default for VfsDispatch {
    fn default() -> Self {
        Self::new()
    }
}

impl VfsDispatch {
    /// Creates an unbound `VfsDispatch` router prior to AFS24/AOS8 registration.
    pub const fn new() -> Self {
        Self {
            storage_endpoint: AbantoEndpointId::NONE,
            fallback_endpoint: AbantoEndpointId::NONE,
            active_generation: 0,
            fallback_generation: 0,
            swap_pending: false,
            swap_count: 0,
            rollback_count: 0,
            dispatched_count: 0,
        }
    }

    /// Binds the active storage broker IPC endpoint (`abanto-os.aos` or early `abantofs.adm`).
    pub fn bind_storage_endpoint(&mut self, endpoint: AbantoEndpointId) -> Result<(), AbantoKernelError> {
        if !endpoint.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.storage_endpoint = endpoint;
        self.fallback_endpoint = endpoint;
        if self.active_generation == 0 {
            self.active_generation = 1;
            self.fallback_generation = 1;
        }
        self.swap_pending = false;
        Ok(())
    }

    /// Atomically begins a zero-downtime live hot-swap from the current storage driver
    /// endpoint (e.g., `abantofs.adm`) to a newer verified driver endpoint (e.g., `abantofs_v25.adm`).
    ///
    /// Keeps the previous endpoint in `fallback_endpoint` until [`Self::commit_live_hotswap`]
    /// succeeds or [`Self::rollback_live_hotswap`] restores it instantaneously.
    pub fn begin_live_hotswap(
        &mut self,
        next_endpoint: AbantoEndpointId,
        next_generation: u64,
    ) -> Result<(), AbantoKernelError> {
        if !self.storage_endpoint.is_valid() {
            return Err(AbantoKernelError::NotFound);
        }
        if self.swap_pending || !next_endpoint.is_valid() || next_endpoint == self.storage_endpoint {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if next_generation <= self.active_generation {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.fallback_endpoint = self.storage_endpoint;
        self.fallback_generation = self.active_generation;
        self.storage_endpoint = next_endpoint;
        self.active_generation = next_generation;
        self.swap_pending = true;
        Ok(())
    }

    /// Commits a pending live hot-swap after health and integrity checks pass.
    pub fn commit_live_hotswap(&mut self) -> Result<u64, AbantoKernelError> {
        if !self.swap_pending {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.fallback_endpoint = self.storage_endpoint;
        self.fallback_generation = self.active_generation;
        self.swap_pending = false;
        self.swap_count = self.swap_count.saturating_add(1);
        Ok(self.active_generation)
    }

    /// Immediately rolls back a failing hot-swap candidate to the previous healthy endpoint.
    pub fn rollback_live_hotswap(&mut self) -> Result<AbantoEndpointId, AbantoKernelError> {
        if !self.swap_pending || !self.fallback_endpoint.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.storage_endpoint = self.fallback_endpoint;
        self.active_generation = self.fallback_generation;
        self.swap_pending = false;
        self.rollback_count = self.rollback_count.saturating_add(1);
        Ok(self.storage_endpoint)
    }

    /// Currently active storage broker endpoint.
    #[inline]
    pub const fn active_endpoint(&self) -> AbantoEndpointId {
        self.storage_endpoint
    }

    /// Returns `true` while a live hot-swap candidate awaits commit or rollback.
    #[inline]
    pub const fn is_swap_pending(&self) -> bool {
        self.swap_pending
    }

    /// Number of committed live hot-swaps performed since boot.
    #[inline]
    pub const fn swap_count(&self) -> u64 {
        self.swap_count
    }

    /// Number of automatic rollbacks performed since boot.
    #[inline]
    pub const fn rollback_count(&self) -> u64 {
        self.rollback_count
    }

    /// Authorizes `req` against `caller_rights` and returns the destination storage endpoint.
    pub fn authorize_and_route(
        &mut self,
        req: VfsDispatchRequest,
        caller_rights: AbantoCapRights,
    ) -> Result<AbantoEndpointId, AbantoKernelError> {
        if !self.storage_endpoint.is_valid() {
            return Err(AbantoKernelError::NotFound);
        }
        let required = match req.op {
            VfsDispatchOp::InspectNode | VfsDispatchOp::ReadStream | VfsDispatchOp::ListCatalog => {
                AbantoCapRights::READ
            }
            VfsDispatchOp::WriteStream | VfsDispatchOp::CommitSnapshot => AbantoCapRights::WRITE,
        };
        if !caller_rights.is_superset_of(required) {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if req.node_id == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if req.offset.checked_add(req.length as u64).is_none() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.dispatched_count = self.dispatched_count.saturating_add(1);
        Ok(self.storage_endpoint)
    }

    /// Total number of authorized requests routed since boot.
    #[inline]
    pub const fn dispatched_count(&self) -> u64 {
        self.dispatched_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_rights_and_overflow_checks_on_vfs_dispatch() {
        let mut vfs = VfsDispatch::new();
        assert!(vfs.bind_storage_endpoint(AbantoEndpointId(42)).is_ok());

        let read_req = VfsDispatchRequest {
            caller: DomainId(3),
            op: VfsDispatchOp::ReadStream,
            node_id: 7,
            offset: 0,
            length: 512,
        };
        assert_eq!(
            vfs.authorize_and_route(read_req, AbantoCapRights::READ),
            Ok(AbantoEndpointId(42))
        );

        let write_req = VfsDispatchRequest {
            op: VfsDispatchOp::WriteStream,
            ..read_req
        };
        assert_eq!(
            vfs.authorize_and_route(write_req, AbantoCapRights::READ),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(vfs.dispatched_count(), 1);
    }

    #[test]
    fn performs_zero_downtime_live_hotswap_and_rollback_for_abantofs() {
        let mut vfs = VfsDispatch::new();
        let ep_v24 = AbantoEndpointId(240);
        let ep_v25 = AbantoEndpointId(250);
        assert_eq!(vfs.bind_storage_endpoint(ep_v24), Ok(()));

        // Failing candidate rolls back instantaneously to abantofs.adm (ep 240)
        assert_eq!(vfs.begin_live_hotswap(ep_v25, 25), Ok(()));
        assert!(vfs.is_swap_pending());
        assert_eq!(vfs.active_endpoint(), ep_v25);
        assert_eq!(vfs.rollback_live_hotswap(), Ok(ep_v24));
        assert_eq!(vfs.active_endpoint(), ep_v24);
        assert_eq!(vfs.rollback_count(), 1);

        // Healthy candidate commits cleanly to abantofs_v25.adm (ep 250)
        assert_eq!(vfs.begin_live_hotswap(ep_v25, 25), Ok(()));
        assert_eq!(vfs.commit_live_hotswap(), Ok(25));
        assert!(!vfs.is_swap_pending());
        assert_eq!(vfs.active_endpoint(), ep_v25);
        assert_eq!(vfs.swap_count(), 1);
    }
}
