// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: abanto-core-sdk
// Environment: #![no_std]
// Dependencies: ONLY abanto-ipc-protocol v1.0 & abanto-kernel-abi v1.0 (zero kernel internals)
// Status: AUTHORED (rustc/cargo verification pending PC toolchain)

//! Core `#![no_std]` SDK for ABANTO Universal Kernel v9.0.
//!
//! Provides safe message envelope builders, version-negotiation helpers,
//! capability attenuation utilities, syscall frame construction, and an
//! abstract [`AbantoTransport`] trait so applications and drivers can be unit
//! tested on a host PC with mock transports before running on bare metal.

#![no_std]

pub use abanto_ipc_protocol::{
    AbantoCapToken, AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError, AbantoIpcHeader, AbantoIpcKind,
    AbantoIpcRights, AbantoQueuePolicy, AbantoSharedWindow, AbantoVersionOffer, ABANTO_IPC_ENVELOPE_MAGIC,
    ABANTO_IPC_MAX_ATTACHED_CAPS, ABANTO_IPC_MAX_INLINE_BYTES, ABANTO_IPC_TIMEOUT_INFINITE,
    ABANTO_IPC_TIMEOUT_POLL, ABANTO_IPC_VERSION_MAJOR, ABANTO_IPC_VERSION_MINOR,
};
pub use abanto_kernel_abi::{
    AbantoArchId, AbantoBootDescriptor, AbantoBootMode, AbantoCapRights, AbantoKernelError, AbantoMemoryKind,
    AbantoMemoryRegion, AbantoSyscallFrame, AbantoSyscallId, ABANTO_BASE_PAGE_BYTES, ABANTO_BOOT_MAGIC,
    ABANTO_KERNEL_ABI_MAJOR, ABANTO_KERNEL_ABI_MINOR,
};

/// SDK crate release identifier.
pub const ABANTO_CORE_SDK_VERSION: &str = "1.0.0";

/// Abstract transport interface decoupling SDK code from live kernel traps.
///
/// On real ABANTO hardware (Phase 2+), a runtime crate implements this trait
/// via the versioned `AbantoSyscallId` trap ABI. In host unit tests, developers
/// supply an in-memory loopback transport.
pub trait AbantoTransport {
    /// Transmit an envelope to its destination endpoint.
    fn send(&mut self, envelope: &AbantoIpcEnvelope) -> Result<(), AbantoIpcError>;

    /// Receive the next available envelope from an owned endpoint.
    fn receive(&mut self, endpoint: AbantoEndpointId) -> Result<AbantoIpcEnvelope, AbantoIpcError>;

    /// Write diagnostic UTF-8 bytes to the platform diagnostic channel.
    fn diag_write(&mut self, message: &[u8]) -> Result<usize, AbantoKernelError>;
}

/// Safe builder for fixed-size [`AbantoIpcEnvelope`] frames.
#[derive(Clone, Copy, Debug)]
pub struct EnvelopeBuilder {
    envelope: AbantoIpcEnvelope,
}

impl EnvelopeBuilder {
    /// Starts building a new envelope stamped with the current IPC protocol version.
    pub const fn new(kind: AbantoIpcKind, sender: AbantoEndpointId, receiver: AbantoEndpointId, opcode: u32) -> Self {
        Self {
            envelope: AbantoIpcEnvelope {
                header: AbantoIpcHeader {
                    magic: ABANTO_IPC_ENVELOPE_MAGIC,
                    version_major: ABANTO_IPC_VERSION_MAJOR,
                    version_minor: ABANTO_IPC_VERSION_MINOR,
                    kind: kind as u16,
                    payload_len: 0,
                    cap_count: 0,
                    queue_policy: AbantoQueuePolicy::RejectNew as u8,
                    flags: 0,
                    sender,
                    receiver,
                    correlation_id: 0,
                    timeout_ns: ABANTO_IPC_TIMEOUT_POLL,
                    opcode,
                    reserved_pad: 0,
                    auth_token: AbantoCapToken::EMPTY,
                },
                caps: [AbantoCapToken::EMPTY; ABANTO_IPC_MAX_ATTACHED_CAPS],
                payload: [0u8; ABANTO_IPC_MAX_INLINE_BYTES],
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
    pub const fn auth(mut self, token: AbantoCapToken) -> Self {
        self.envelope.header.auth_token = token;
        self
    }

    /// Sets the queue saturation policy.
    pub const fn queue_policy(mut self, policy: AbantoQueuePolicy) -> Self {
        self.envelope.header.queue_policy = policy as u8;
        self
    }

    /// Copies bounded inline payload bytes into the envelope.
    pub fn payload(mut self, bytes: &[u8]) -> Result<Self, AbantoIpcError> {
        if bytes.len() > ABANTO_IPC_MAX_INLINE_BYTES {
            return Err(AbantoIpcError::PayloadTooLarge);
        }
        self.envelope.payload[..bytes.len()].copy_from_slice(bytes);
        self.envelope.header.payload_len = bytes.len() as u16;
        Ok(self)
    }

    /// Appends a capability token to the transfer list (up to `ABANTO_IPC_MAX_ATTACHED_CAPS`).
    pub fn attach_cap(mut self, token: AbantoCapToken) -> Result<Self, AbantoIpcError> {
        let idx = self.envelope.header.cap_count as usize;
        if idx >= ABANTO_IPC_MAX_ATTACHED_CAPS {
            return Err(AbantoIpcError::TooManyCapabilities);
        }
        self.envelope.caps[idx] = token;
        self.envelope.header.cap_count += 1;
        Ok(self)
    }

    /// Validates all v1.0 wire invariants and yields the completed envelope.
    pub const fn build(self) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
        match self.envelope.header.validate() {
            Ok(()) => Ok(self.envelope),
            Err(err) => Err(err),
        }
    }
}

/// Validates that an attenuated child capability mask does not escalate privileges.
#[inline]
pub const fn verify_attenuation(parent: AbantoCapRights, child: AbantoCapRights) -> Result<AbantoCapRights, AbantoKernelError> {
    if parent.is_superset_of(child) {
        Ok(child)
    } else {
        Err(AbantoKernelError::CapabilityDenied)
    }
}

/// Negotiates a mutually compatible IPC protocol version between this SDK and a peer.
#[inline]
pub const fn negotiate_ipc_version(peer: AbantoVersionOffer) -> Result<(u16, u16), AbantoIpcError> {
    let local = AbantoVersionOffer {
        major: ABANTO_IPC_VERSION_MAJOR,
        min_minor: 0,
        max_minor: ABANTO_IPC_VERSION_MINOR,
        reserved: 0,
    };
    local.negotiate(peer)
}

/// Builds a normalized [`AbantoSyscallFrame`] without issuing any architecture trap.
#[inline]
pub const fn build_syscall_frame(id: AbantoSyscallId, args: [u64; 6]) -> AbantoSyscallFrame {
    AbantoSyscallFrame {
        id: id as u64,
        args,
        ret: AbantoKernelError::Ok as i64,
        ret_aux: 0,
    }
}

/// Returns `true` when `byte_len` is a non-zero multiple of the base 4 KiB page quantum.
#[inline]
pub const fn is_page_aligned_nonzero(byte_len: u64) -> bool {
    byte_len != 0 && (byte_len & (ABANTO_BASE_PAGE_BYTES - 1)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_builder_roundtrip_validation() {
        let env = EnvelopeBuilder::new(AbantoIpcKind::Request, AbantoEndpointId(10), AbantoEndpointId(20), 42)
            .correlation(7)
            .auth(AbantoCapToken(99))
            .payload(b"ABANTO")
            .expect("payload fits")
            .attach_cap(AbantoCapToken(101))
            .expect("cap fits")
            .build()
            .expect("valid header");

        assert_eq!(env.header.magic, ABANTO_IPC_ENVELOPE_MAGIC);
        assert_eq!(env.header.payload_len, 6);
        assert_eq!(env.header.cap_count, 1);
        assert_eq!(&env.payload[..6], b"ABANTO");
        assert_eq!(env.caps[0], AbantoCapToken(101));
    }

    #[test]
    fn rejects_drop_oldest_for_request() {
        let res = EnvelopeBuilder::new(AbantoIpcKind::Request, AbantoEndpointId(1), AbantoEndpointId(2), 1)
            .queue_policy(AbantoQueuePolicy::DropOldestEvent)
            .build();
        assert_eq!(res.err(), Some(AbantoIpcError::PolicyViolation));
    }

    #[test]
    fn prevents_capability_escalation() {
        let parent = AbantoCapRights::READ;
        let escalated = AbantoCapRights(AbantoCapRights::READ.0 | AbantoCapRights::WRITE.0);
        assert_eq!(verify_attenuation(parent, escalated), Err(AbantoKernelError::CapabilityDenied));
    }
}
