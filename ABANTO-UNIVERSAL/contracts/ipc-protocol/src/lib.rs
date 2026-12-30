// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Contract: auk-ipc-protocol v1.0.0
// Phase: Phase 1 — Foundation Contract (Original Design)
// Status: CONTRACT AUTHORED (Host/bare-metal rustc verification pending PC toolchain)

//! Original capability-based inter-process communication (IPC) contract for
//! ABANTO Universal Kernel v9.0.
//!
//! This crate defines wire-stable `#[repr(C)]` headers, endpoint handles,
//! capability descriptors, version negotiation, shared-memory grants, and
//! bounded error codes shared between independent system cores.

#![no_std]

/// Major version of the AUK IPC wire protocol. Breaking changes increment this.
pub const AUK_IPC_VERSION_MAJOR: u16 = 1;

/// Minor version of the AUK IPC wire protocol. Backward-compatible additions increment this.
pub const AUK_IPC_VERSION_MINOR: u16 = 0;

/// Fixed magic tag identifying an AUK IPC v9 envelope ("AUK9").
pub const AUK_IPC_ENVELOPE_MAGIC: u32 = 0x4155_4B39;

/// Maximum inline payload size carried directly inside a single IPC frame (bytes).
pub const AUK_IPC_MAX_INLINE_BYTES: usize = 256;

/// Maximum capability tokens transferable in a single IPC envelope.
pub const AUK_IPC_MAX_ATTACHED_CAPS: usize = 4;

/// Special timeout value meaning "return immediately without blocking".
pub const AUK_IPC_TIMEOUT_POLL: u64 = 0;

/// Special timeout value meaning "block until delivered or endpoint closed".
pub const AUK_IPC_TIMEOUT_INFINITE: u64 = u64::MAX;

/// Opaque identifier of a registered IPC endpoint within a protection domain.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AukEndpointId(pub u64);

impl AukEndpointId {
    /// Reserved sentinel value representing no destination endpoint.
    pub const NONE: Self = Self(0);

    /// Returns `true` when the identifier refers to a non-sentinel endpoint.
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Opaque identifier of a kernel-tracked capability slot held by a caller.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AukCapToken(pub u64);

impl AukCapToken {
    /// Sentinel value representing an empty capability slot.
    pub const EMPTY: Self = Self(0);
}

/// Communication pattern carried by an IPC envelope.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukIpcKind {
    /// One-way fire-and-forget message.
    Post = 1,
    /// Synchronous request expecting a matching correlation reply.
    Request = 2,
    /// Reply corresponding to an earlier `Request` correlation identifier.
    Reply = 3,
    /// Asynchronous event notification pushed from publisher to subscriber.
    Event = 4,
    /// Protocol version negotiation handshake prior to service traffic.
    NegotiateVersion = 5,
    /// Shared-memory window grant offering zero-copy access with explicit bounds.
    SharedMemoryGrant = 6,
}

/// Bounded queue saturation policy for an IPC endpoint.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukQueuePolicy {
    /// Reject new messages with `AukIpcError::QueueFull` when capacity is reached.
    RejectNew = 0,
    /// Evict the oldest unread notification (allowed only for `AukIpcKind::Event`).
    DropOldestEvent = 1,
}

/// Explicit permission bits governing an IPC capability grant.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukIpcRights(pub u32);

impl AukIpcRights {
    /// Permission to enqueue messages onto the target endpoint.
    pub const SEND: Self = Self(1 << 0);
    /// Permission to dequeue messages from the target endpoint.
    pub const RECEIVE: Self = Self(1 << 1);
    /// Permission to duplicate and delegate a subset of these rights.
    pub const DELEGATE: Self = Self(1 << 2);
    /// Permission to attach a bounded shared-memory descriptor.
    pub const SHARE_MEMORY: Self = Self(1 << 3);
    /// Permission to subscribe to asynchronous endpoint events.
    pub const SUBSCRIBE: Self = Self(1 << 4);

    /// Returns `true` if `self` contains every bit specified in `required`.
    #[inline]
    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }
}

/// Result status returned by IPC transport and validation routines.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukIpcError {
    /// Operation completed without error.
    Ok = 0,
    /// Envelope magic tag did not match `AUK_IPC_ENVELOPE_MAGIC`.
    InvalidMagic = 1,
    /// Remote peer does not support the requested major protocol version.
    VersionMismatch = 2,
    /// Supplied capability token is empty, revoked, or lacks required rights.
    PermissionDenied = 3,
    /// Target endpoint does not exist or has been closed.
    EndpointClosed = 4,
    /// Target endpoint queue is full under `AukQueuePolicy::RejectNew`.
    QueueFull = 5,
    /// Operation exceeded its caller-specified timeout deadline (nanoseconds).
    TimedOut = 6,
    /// Payload length exceeded `AUK_IPC_MAX_INLINE_BYTES`.
    PayloadTooLarge = 7,
    /// Shared-memory grant violated page alignment or non-zero length rules.
    InvalidMemoryWindow = 8,
    /// Sender attempted to attach more than `AUK_IPC_MAX_ATTACHED_CAPS` tokens.
    TooManyCapabilities = 9,
    /// Queue policy is incompatible with the message kind.
    PolicyViolation = 10,
}

/// Version negotiation record exchanged before domain-specific traffic.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukVersionOffer {
    /// Major protocol version offered by the initiating domain.
    pub major: u16,
    /// Minimum compatible minor version accepted by the initiator.
    pub min_minor: u16,
    /// Highest minor version implemented by the initiator.
    pub max_minor: u16,
    /// Reserved for future feature-flag negotiation (must be zero in v1.0).
    pub reserved: u16,
}

impl AukVersionOffer {
    /// Negotiates the highest mutually supported minor version within the same major version.
    pub const fn negotiate(self, peer: Self) -> Result<(u16, u16), AukIpcError> {
        if self.major != peer.major {
            return Err(AukIpcError::VersionMismatch);
        }
        let low = if self.min_minor > peer.min_minor {
            self.min_minor
        } else {
            peer.min_minor
        };
        let high = if self.max_minor < peer.max_minor {
            self.max_minor
        } else {
            peer.max_minor
        };
        if low > high {
            Err(AukIpcError::VersionMismatch)
        } else {
            Ok((self.major, high))
        }
    }
}

/// Bounded zero-copy shared memory descriptor attached to an IPC exchange.
///
/// The kernel enforces that the backing frames are mapped exclusively with the
/// declared rights and remain immutable to unauthorized domains.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukSharedWindow {
    /// Kernel-assigned region handle.
    pub region_handle: u64,
    /// Byte length of the shared window (must be a non-zero multiple of 4096).
    pub byte_len: u64,
    /// Starting offset within the region visible to the receiver.
    pub offset: u64,
    /// Access flags (bit 0 = read, bit 1 = write, bit 2 = transfer ownership).
    pub access_flags: u32,
    /// Reserved alignment padding (must be zero).
    pub reserved: u32,
}

impl AukSharedWindow {
    /// Validates alignment and non-zero size invariants prior to mapping.
    pub const fn validate(&self) -> Result<(), AukIpcError> {
        if self.region_handle == 0 || self.byte_len == 0 {
            return Err(AukIpcError::InvalidMemoryWindow);
        }
        if (self.byte_len & 0xFFF) != 0 || (self.offset & 0xFFF) != 0 {
            return Err(AukIpcError::InvalidMemoryWindow);
        }
        Ok(())
    }
}

/// Fixed 64-byte ABI header prefixed to every AUK IPC envelope.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukIpcHeader {
    /// Magic value; must equal `AUK_IPC_ENVELOPE_MAGIC`.
    pub magic: u32,
    /// Protocol major version.
    pub version_major: u16,
    /// Protocol minor version.
    pub version_minor: u16,
    /// Message kind discriminant (`AukIpcKind`).
    pub kind: u16,
    /// Number of valid inline payload bytes following this header.
    pub payload_len: u16,
    /// Number of attached capability tokens (`0..=AUK_IPC_MAX_ATTACHED_CAPS`).
    pub cap_count: u8,
    /// Queue saturation policy (`AukQueuePolicy`).
    pub queue_policy: u8,
    /// Reserved header flags (must be zero in v1.0).
    pub flags: u16,
    /// Originating endpoint handle (filled/verified by kernel transport).
    pub sender: AukEndpointId,
    /// Destination endpoint handle.
    pub receiver: AukEndpointId,
    /// Correlation token pairing a `Request` with its `Reply`.
    pub correlation_id: u64,
    /// Relative timeout in nanoseconds (`0` = poll, `u64::MAX` = infinite).
    pub timeout_ns: u64,
    /// Caller-defined operation code scoped to the receiving service contract.
    pub opcode: u32,
    /// Reserved alignment padding (must be zero in v1.0).
    pub reserved_pad: u32,
    /// Capability token authorizing this transmission.
    pub auth_token: AukCapToken,
}

impl AukIpcHeader {
    /// Returns `Ok(())` when the header satisfies all protocol v1.0 invariants.
    pub const fn validate(&self) -> Result<(), AukIpcError> {
        if self.magic != AUK_IPC_ENVELOPE_MAGIC {
            return Err(AukIpcError::InvalidMagic);
        }
        if self.version_major != AUK_IPC_VERSION_MAJOR {
            return Err(AukIpcError::VersionMismatch);
        }
        if (self.payload_len as usize) > AUK_IPC_MAX_INLINE_BYTES {
            return Err(AukIpcError::PayloadTooLarge);
        }
        if (self.cap_count as usize) > AUK_IPC_MAX_ATTACHED_CAPS {
            return Err(AukIpcError::TooManyCapabilities);
        }
        if self.queue_policy == (AukQueuePolicy::DropOldestEvent as u8)
            && self.kind != (AukIpcKind::Event as u16)
        {
            return Err(AukIpcError::PolicyViolation);
        }
        Ok(())
    }
}

/// Complete fixed-size inline IPC frame passed across protection boundaries.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug)]
pub struct AukIpcEnvelope {
    /// Fixed protocol header.
    pub header: AukIpcHeader,
    /// Attached capability slots valid up to `header.cap_count`.
    pub caps: [AukCapToken; AUK_IPC_MAX_ATTACHED_CAPS],
    /// Inline message bytes valid up to `header.payload_len`.
    pub payload: [u8; AUK_IPC_MAX_INLINE_BYTES],
}

// Compile-time layout assertions (verified once rustc runs on PC).
const _: [(); 64] = [(); core::mem::size_of::<AukIpcHeader>()];
const _: [(); 32] = [(); core::mem::size_of::<AukSharedWindow>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_size_and_validation() {
        let hdr = AukIpcHeader {
            magic: AUK_IPC_ENVELOPE_MAGIC,
            version_major: AUK_IPC_VERSION_MAJOR,
            version_minor: AUK_IPC_VERSION_MINOR,
            kind: AukIpcKind::Request as u16,
            payload_len: 16,
            cap_count: 1,
            queue_policy: AukQueuePolicy::RejectNew as u8,
            flags: 0,
            sender: AukEndpointId(1),
            receiver: AukEndpointId(2),
            correlation_id: 99,
            timeout_ns: AUK_IPC_TIMEOUT_POLL,
            opcode: 7,
            reserved_pad: 0,
            auth_token: AukCapToken::EMPTY,
        };
        assert_eq!(core::mem::size_of::<AukIpcHeader>(), 64);
        assert_eq!(hdr.validate(), Ok(()));
    }

    #[test]
    fn version_negotiation_matrix() {
        let a = AukVersionOffer { major: 1, min_minor: 0, max_minor: 3, reserved: 0 };
        let b = AukVersionOffer { major: 1, min_minor: 1, max_minor: 2, reserved: 0 };
        assert_eq!(a.negotiate(b), Ok((1, 2)));

        let incompatible = AukVersionOffer { major: 2, min_minor: 0, max_minor: 0, reserved: 0 };
        assert_eq!(a.negotiate(incompatible), Err(AukIpcError::VersionMismatch));
    }
}
