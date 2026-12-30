// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Kernel Core — IPC Transport)
// Environment: #![no_std], zero unsafe, zero alloc

//! Fixed-capacity, capability-checked IPC endpoint registry and ring queues.
//!
//! Connects independent cores (`abanto-kernel.akb`, `abanto-os.aos`,
//! `asutra-gui.aui`, drivers, CLI, and apps) strictly over `abanto-ipc-protocol`
//! envelopes without shared private memory or heap allocation.

use abanto_ipc_protocol::{
    AbantoCapToken, AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError, AbantoIpcHeader, AbantoIpcKind,
    AbantoQueuePolicy, ABANTO_IPC_ENVELOPE_MAGIC, ABANTO_IPC_MAX_ATTACHED_CAPS, ABANTO_IPC_MAX_INLINE_BYTES,
    ABANTO_IPC_VERSION_MAJOR, ABANTO_IPC_VERSION_MINOR,
};

use crate::kernel_core::domain::DomainId;

/// Maximum concurrent IPC endpoints allocated in static Ring-0 storage.
pub const MAX_IPC_ENDPOINTS: usize = 16;

/// Bounded inline envelope queue depth per IPC endpoint.
pub const IPC_QUEUE_CAPACITY: usize = 8;

/// Returns a zero-initialized canonical `AbantoIpcEnvelope`.
pub const fn empty_envelope() -> AbantoIpcEnvelope {
    AbantoIpcEnvelope {
        header: AbantoIpcHeader {
            magic: ABANTO_IPC_ENVELOPE_MAGIC,
            version_major: ABANTO_IPC_VERSION_MAJOR,
            version_minor: ABANTO_IPC_VERSION_MINOR,
            kind: AbantoIpcKind::Post as u16,
            payload_len: 0,
            cap_count: 0,
            queue_policy: AbantoQueuePolicy::RejectNew as u8,
            flags: 0,
            sender: AbantoEndpointId::NONE,
            receiver: AbantoEndpointId::NONE,
            correlation_id: 0,
            timeout_ns: 0,
            opcode: 0,
            reserved_pad: 0,
            auth_token: AbantoCapToken::EMPTY,
        },
        caps: [AbantoCapToken::EMPTY; ABANTO_IPC_MAX_ATTACHED_CAPS],
        payload: [0u8; ABANTO_IPC_MAX_INLINE_BYTES],
    }
}

/// Static ring queue backing one registered IPC endpoint.
#[derive(Clone, Copy, Debug)]
pub struct IpcEndpoint {
    id: AbantoEndpointId,
    owner: DomainId,
    active: bool,
    head: usize,
    len: usize,
    queue: [AbantoIpcEnvelope; IPC_QUEUE_CAPACITY],
}

impl IpcEndpoint {
    const fn empty() -> Self {
        Self {
            id: AbantoEndpointId::NONE,
            owner: DomainId::KERNEL,
            active: false,
            head: 0,
            len: 0,
            queue: [empty_envelope(); IPC_QUEUE_CAPACITY],
        }
    }

    /// Returns the number of queued unread envelopes.
    #[inline]
    pub const fn queued_len(&self) -> usize {
        self.len
    }

    /// Returns the owning protection domain.
    #[inline]
    pub const fn owner(&self) -> DomainId {
        self.owner
    }
}

/// Static Ring-0 IPC router connecting independent system domains.
#[derive(Clone, Copy, Debug)]
pub struct IpcRouter {
    endpoints: [IpcEndpoint; MAX_IPC_ENDPOINTS],
    next_id: u64,
}

impl Default for IpcRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl IpcRouter {
    /// Creates an empty IPC router with zero heap usage.
    pub const fn new() -> Self {
        Self {
            endpoints: [IpcEndpoint::empty(); MAX_IPC_ENDPOINTS],
            next_id: 1,
        }
    }

    /// Allocates a new IPC endpoint owned by `owner`.
    pub fn create_endpoint(&mut self, owner: DomainId) -> Result<AbantoEndpointId, AbantoIpcError> {
        let mut slot = None;
        let mut i = 0usize;
        while i < MAX_IPC_ENDPOINTS {
            if !self.endpoints[i].active {
                slot = Some(i);
                break;
            }
            i += 1;
        }
        let idx = slot.ok_or(AbantoIpcError::QueueFull)?;
        let id = AbantoEndpointId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.endpoints[idx] = IpcEndpoint {
            id,
            owner,
            active: true,
            head: 0,
            len: 0,
            queue: [empty_envelope(); IPC_QUEUE_CAPACITY],
        };
        Ok(id)
    }

    /// Closes an endpoint owned by `caller` (or kernel).
    pub fn close_endpoint(
        &mut self,
        caller: DomainId,
        id: AbantoEndpointId,
    ) -> Result<(), AbantoIpcError> {
        let idx = self.find_index(id).ok_or(AbantoIpcError::EndpointClosed)?;
        if caller != DomainId::KERNEL && self.endpoints[idx].owner != caller {
            return Err(AbantoIpcError::PermissionDenied);
        }
        self.endpoints[idx].active = false;
        self.endpoints[idx].len = 0;
        self.endpoints[idx].head = 0;
        Ok(())
    }

    /// Validates and enqueues `envelope` onto `envelope.header.receiver`.
    ///
    /// Enforces protocol v1.x invariants and `AbantoQueuePolicy::DropOldestEvent`
    /// strictly for `AbantoIpcKind::Event` frames.
    pub fn send(&mut self, envelope: AbantoIpcEnvelope) -> Result<(), AbantoIpcError> {
        envelope.header.validate()?;
        let target_idx = self
            .find_index(envelope.header.receiver)
            .ok_or(AbantoIpcError::EndpointClosed)?;
        let ep = &mut self.endpoints[target_idx];
        if ep.len < IPC_QUEUE_CAPACITY {
            let tail = (ep.head + ep.len) % IPC_QUEUE_CAPACITY;
            ep.queue[tail] = envelope;
            ep.len += 1;
            return Ok(());
        }
        if envelope.header.queue_policy == (AbantoQueuePolicy::DropOldestEvent as u8)
            && envelope.header.kind == (AbantoIpcKind::Event as u16)
        {
            ep.queue[ep.head] = envelope;
            ep.head = (ep.head + 1) % IPC_QUEUE_CAPACITY;
            return Ok(());
        }
        Err(AbantoIpcError::QueueFull)
    }

    /// Dequeues the oldest pending envelope for `endpoint` if owned by `caller`.
    pub fn receive(
        &mut self,
        caller: DomainId,
        endpoint: AbantoEndpointId,
    ) -> Result<Option<AbantoIpcEnvelope>, AbantoIpcError> {
        let idx = self.find_index(endpoint).ok_or(AbantoIpcError::EndpointClosed)?;
        if caller != DomainId::KERNEL && self.endpoints[idx].owner != caller {
            return Err(AbantoIpcError::PermissionDenied);
        }
        let ep = &mut self.endpoints[idx];
        if ep.len == 0 {
            return Ok(None);
        }
        let env = ep.queue[ep.head];
        ep.head = (ep.head + 1) % IPC_QUEUE_CAPACITY;
        ep.len -= 1;
        Ok(Some(env))
    }

    /// Returns the number of queued envelopes awaiting delivery on `endpoint`.
    pub fn queued_len(&self, endpoint: AbantoEndpointId) -> Option<usize> {
        let idx = self.find_index(endpoint)?;
        Some(self.endpoints[idx].len)
    }

    fn find_index(&self, id: AbantoEndpointId) -> Option<usize> {
        if !id.is_valid() {
            return None;
        }
        let mut i = 0usize;
        while i < MAX_IPC_ENDPOINTS {
            if self.endpoints[i].active && self.endpoints[i].id == id {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivers_fifo_and_enforces_queue_saturation_policy() {
        let mut router = IpcRouter::new();
        let os_ep = router.create_endpoint(DomainId(1)).expect("os ep");
        let gui_ep = router.create_endpoint(DomainId(2)).expect("gui ep");

        let mut env = empty_envelope();
        env.header.sender = os_ep;
        env.header.receiver = gui_ep;
        env.header.payload_len = 7;
        env.payload[..7].copy_from_slice(b"ABANTO!");

        for i in 0..IPC_QUEUE_CAPACITY {
            env.header.correlation_id = i as u64;
            assert_eq!(router.send(env), Ok(()));
        }
        assert_eq!(router.send(env), Err(AbantoIpcError::QueueFull));

        // Event with DropOldestEvent policy replaces oldest unread slot cleanly.
        let mut event = env;
        event.header.kind = AbantoIpcKind::Event as u16;
        event.header.queue_policy = AbantoQueuePolicy::DropOldestEvent as u8;
        event.header.correlation_id = 999;
        assert_eq!(router.send(event), Ok(()));

        // Wrong owner cannot receive.
        assert_eq!(
            router.receive(DomainId(1), gui_ep).err(),
            Some(AbantoIpcError::PermissionDenied)
        );
        // Oldest entry (0) was dropped; first dequeued is correlation_id 1.
        let first = router
            .receive(DomainId(2), gui_ep)
            .expect("ok")
            .expect("msg");
        assert_eq!(first.header.correlation_id, 1);
    }
}
