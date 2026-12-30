// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: auk-core-sdk
// Environment: #![no_std]
// Dependencies: ONLY auk-ipc-protocol v1.0 & auk-kernel-abi v1.0 (zero kernel internals)
// Status: AUTHORED (rustc/cargo verification pending PC toolchain)

//! Core `#![no_std]` SDK for ABANTO Universal Kernel v9.0.
//!
//! Provides safe message envelope builders, version-negotiation helpers,
//! capability attenuation utilities, syscall frame construction, and an
//! abstract [`AukTransport`] trait so applications and drivers can be unit
//! tested on a host PC with mock transports before running on bare metal.

#![no_std]

pub use auk_ipc_protocol::{
    AukCapToken, AukEndpointId, AukIpcEnvelope, AukIpcError, AukIpcHeader, AukIpcKind,
    AukIpcRights, AukQueuePolicy, AukSharedWindow, AukVersionOffer, AUK_IPC_ENVELOPE_MAGIC,
    AUK_IPC_MAX_ATTACHED_CAPS, AUK_IPC_MAX_INLINE_BYTES, AUK_IPC_TIMEOUT_INFINITE,
    AUK_IPC_TIMEOUT_POLL, AUK_IPC_VERSION_MAJOR, AUK_IPC_VERSION_MINOR,
};
pub use auk_kernel_abi::{
    AukArchId, AukBootDescriptor, AukBootMode, AukCapRights, AukKernelError, AukMemoryKind,
    AukMemoryRegion, AukSyscallFrame, AukSyscallId, AUK_BASE_PAGE_BYTES, AUK_BOOT_MAGIC,
    AUK_KERNEL_ABI_MAJOR, AUK_KERNEL_ABI_MINOR,
};

/// SDK crate release identifier.
pub const AUK_CORE_SDK_VERSION: &str = "1.0.0";

/// Abstract transport interface decoupling SDK code from live kernel traps.
///
/// On real ABANTO hardware (Phase 2+), a runtime crate implements this trait
/// via the versioned `AukSyscallId` trap ABI. In host unit tests, developers
/// supply an in-memory loopback transport.
pub trait AukTransport {
    /// Transmit an envelope to its destination endpoint.
    fn send(&mut self, envelope: &AukIpcEnvelope) -> Result<(), AukIpcError>;

    /// Receive the next available envelope from an owned endpoint.
    fn receive(&mut self, endpoint: AukEndpointId) -> Result<AukIpcEnvelope, AukIpcError>;

    /// Write diagnostic UTF-8 bytes to the platform diagnostic channel.
    fn diag_write(&mut self, message: &[u8]) -> Result<usize, AukKernelError>;
}

/// Safe builder for fixed-size [`AukIpcEnvelope`] frames.
#[derive(Clone, Copy, Debug)]
pub struct EnvelopeBuilder {
    envelope: AukIpcEnvelope,
}

impl EnvelopeBuilder {
    /// Starts building a new envelope stamped with the current IPC protocol version.
    pub const fn new(kind: AukIpcKind, sender: AukEndpointId, receiver: AukEndpointId, opcode: u32) -> Self {
        Self {
            envelope: AukIpcEnvelope {
                header: AukIpcHeader {
                    magic: AUK_IPC_ENVELOPE_MAGIC,
                    version_major: AUK_IPC_VERSION_MAJOR,
                    version_minor: AUK_IPC_VERSION_MINOR,
                    kind: kind as u16,
                    payload_len: 0,
                    cap_count: 0,
                    queue_policy: AukQueuePolicy::RejectNew as u8,
                    flags: 0,
                    sender,
                    receiver,
                    correlation_id: 0,
                    timeout_ns: AUK_IPC_TIMEOUT_POLL,
                    opcode,
                    reserved_pad: 0,
                    auth_token: AukCapToken::EMPTY,
                },
                caps: [AukCapToken::EMPTY; AUK_IPC_MAX_ATTACHED_CAPS],
                payload: [0u8; AUK_IPC_MAX_INLINE_BYTES],
            },
        }
    }

    /// Sets the correlation identifier used to pair requests with replies.
    pub const fn correlation(mut self, id: u64) -> Self {
        self.envelope.header.correlation_id = id;
        self
    }

    /// Sets the relative timeout deadline in nanoseconds.
    pub const fn timeout_ns(mut self, timeout_ns: u64) -> Self {
        self.envelope.header.timeout_ns = timeout_ns;
        self
    }

    /// Attaches the capability token authorizing this transmission.
    pub const fn auth(mut self, token: AukCapToken) -> Self {
        self.envelope.header.auth_token = token;
        self
    }

    /// Sets the queue saturation policy.
    pub const fn queue_policy(mut self, policy: AukQueuePolicy) -> Self {
        self.envelope.header.queue_policy = policy as u8;
        self
    }

    /// Copies bounded inline payload bytes into the envelope.
    pub fn payload(mut self, bytes: &[u8]) -> Result<Self, AukIpcError> {
        if bytes.len() > AUK_IPC_MAX_INLINE_BYTES {
            return Err(AukIpcError::PayloadTooLarge);
        }
        self.envelope.payload[..bytes.len()].copy_from_slice(bytes);
        self.envelope.header.payload_len = bytes.len() as u16;
        Ok(self)
    }

    /// Appends a capability token to the transfer list (up to `AUK_IPC_MAX_ATTACHED_CAPS`).
    pub fn attach_cap(mut self, token: AukCapToken) -> Result<Self, AukIpcError> {
        let idx = self.envelope.header.cap_count as usize;
        if idx >= AUK_IPC_MAX_ATTACHED_CAPS {
            return Err(AukIpcError::TooManyCapabilities);
        }
        self.envelope.caps[idx] = token;
        self.envelope.header.cap_count += 1;
        Ok(self)
    }

    /// Validates all v1.0 wire invariants and yields the completed envelope.
    pub const fn build(self) -> Result<AukIpcEnvelope, AukIpcError> {
        match self.envelope.header.validate() {
            Ok(()) => Ok(self.envelope),
            Err(err) => Err(err),
        }
    }
}

/// Validates that an attenuated child capability mask does not escalate privileges.
#[inline]
pub const fn verify_attenuation(parent: AukCapRights, child: AukCapRights) -> Result<AukCapRights, AukKernelError> {
    if parent.is_superset_of(child) {
        Ok(child)
    } else {
        Err(AukKernelError::CapabilityDenied)
    }
}

/// Negotiates a mutually compatible IPC protocol version between this SDK and a peer.
#[inline]
pub const fn negotiate_ipc_version(peer: AukVersionOffer) -> Result<(u16, u16), AukIpcError> {
    let local = AukVersionOffer {
        major: AUK_IPC_VERSION_MAJOR,
        min_minor: 0,
        max_minor: AUK_IPC_VERSION_MINOR,
        reserved: 0,
    };
    local.negotiate(peer)
}

/// Builds a normalized [`AukSyscallFrame`] without issuing any architecture trap.
#[inline]
pub const fn build_syscall_frame(id: AukSyscallId, args: [u64; 6]) -> AukSyscallFrame {
    AukSyscallFrame {
        id: id as u64,
        args,
        ret: AukKernelError::Ok as i64,
        ret_aux: 0,
    }
}

/// Returns `true` when `byte_len` is a non-zero multiple of the base 4 KiB page quantum.
#[inline]
pub const fn is_page_aligned_nonzero(byte_len: u64) -> bool {
    byte_len != 0 && (byte_len & (AUK_BASE_PAGE_BYTES - 1)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_builder_roundtrip_validation() {
        let env = EnvelopeBuilder::new(AukIpcKind::Request, AukEndpointId(10), AukEndpointId(20), 42)
            .correlation(7)
            .auth(AukCapToken(99))
            .payload(b"ABANTO")
            .expect("payload fits")
            .attach_cap(AukCapToken(101))
            .expect("cap fits")
            .build()
            .expect("valid header");

        assert_eq!(env.header.magic, AUK_IPC_ENVELOPE_MAGIC);
        assert_eq!(env.header.payload_len, 6);
        assert_eq!(env.header.cap_count, 1);
        assert_eq!(&env.payload[..6], b"ABANTO");
        assert_eq!(env.caps[0], AukCapToken(101));
    }

    #[test]
    fn rejects_drop_oldest_for_request() {
        let res = EnvelopeBuilder::new(AukIpcKind::Request, AukEndpointId(1), AukEndpointId(2), 1)
            .queue_policy(AukQueuePolicy::DropOldestEvent)
            .build();
        assert_eq!(res.err(), Some(AukIpcError::PolicyViolation));
    }

    #[test]
    fn prevents_capability_escalation() {
        let parent = AukCapRights::READ;
        let escalated = AukCapRights(AukCapRights::READ.0 | AukCapRights::WRITE.0);
        assert_eq!(verify_attenuation(parent, escalated), Err(AukKernelError::CapabilityDenied));
    }
}
