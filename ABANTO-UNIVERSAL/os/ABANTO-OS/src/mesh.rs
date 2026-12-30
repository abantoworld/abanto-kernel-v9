// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (`abanto-os.aos` · AOS8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **`0xAB80` Mesh** discovery and peer-frame protocol for `ABANTO-OS`.
//!
//! Coordinates headless peer nodes across Desktop, Server, Mobile, Embedded,
//! and IoT deployments using a fixed 24-byte wire header (`MESH_MAGIC_AB80 = 0xAB80`).

use core::mem::{align_of, size_of};

/// Canonical 16-bit protocol signature for the ABANTO Mesh (`0xAB80`).
pub const MESH_MAGIC_AB80: u16 = 0xAB80;

/// Current ABANTO Mesh wire protocol version.
pub const MESH_PROTOCOL_VERSION: u8 = 1;

/// Maximum concurrent mesh peer records tracked inside static OS memory.
pub const MAX_MESH_PEERS: usize = 32;

/// Mesh frame kinds exchanged over `0xAB80`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshFrameKind {
    /// Periodic peer beacon advertising node ID and architecture mask.
    Beacon = 1,
    /// Explicit peer acknowledgment / heartbeat.
    Heartbeat = 2,
    /// Directed capability-scoped service relay frame.
    ServiceRelay = 3,
    /// Distributed snapshot / state synchronization notice.
    StateSync = 4,
}

/// Errors emitted by `0xAB80` Mesh validation and peer tracking.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshError {
    /// Frame signature did not match `0xAB80`.
    InvalidMagic = 1,
    /// Frame protocol version is unsupported.
    UnsupportedVersion = 2,
    /// Frame kind discriminant was unrecognized.
    InvalidKind = 3,
    /// Zero node identifier is reserved/invalid.
    InvalidNodeId = 4,
    /// Peer registry is full.
    PeerTableFull = 5,
}

/// Fixed 24-byte `0xAB80` Mesh frame header (padding-free, `#[repr(C, align(8))]`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshFrameHeader {
    /// Must equal `MESH_MAGIC_AB80` (`0xAB80`).
    pub magic: u16,
    /// Wire protocol version (`MESH_PROTOCOL_VERSION`).
    pub version: u8,
    /// Message kind (`MeshFrameKind`).
    pub kind: u8,
    /// Payload byte length following this 24-byte header.
    pub payload_len: u32,
    /// Originating mesh node identifier.
    pub src_node_id: u64,
    /// Target mesh node identifier (`0` for broadcast beacon).
    pub dst_node_id: u64,
}

impl MeshFrameHeader {
    /// Validates magic (`0xAB80`), version, kind, and non-zero source identity.
    pub const fn validate(&self) -> Result<MeshFrameKind, MeshError> {
        if self.magic != MESH_MAGIC_AB80 {
            return Err(MeshError::InvalidMagic);
        }
        if self.version != MESH_PROTOCOL_VERSION {
            return Err(MeshError::UnsupportedVersion);
        }
        if self.src_node_id == 0 {
            return Err(MeshError::InvalidNodeId);
        }
        match self.kind {
            1 => Ok(MeshFrameKind::Beacon),
            2 => Ok(MeshFrameKind::Heartbeat),
            3 => Ok(MeshFrameKind::ServiceRelay),
            4 => Ok(MeshFrameKind::StateSync),
            _ => Err(MeshError::InvalidKind),
        }
    }
}

/// Static record for a discovered `0xAB80` Mesh peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshPeer {
    /// Unique mesh node identifier.
    pub node_id: u64,
    /// Target architecture bitmask advertised by the peer (`0b111` = x86_64/AArch64/RISC-V 64).
    pub arch_mask: u16,
    /// Last monotonic heartbeat timestamp (nanoseconds).
    pub last_seen_ns: u64,
    /// Occupancy flag.
    pub active: bool,
}

impl MeshPeer {
    const fn empty() -> Self {
        Self {
            node_id: 0,
            arch_mask: 0,
            last_seen_ns: 0,
            active: false,
        }
    }
}

/// Zero-heap `0xAB80` Mesh peer discovery table.
#[derive(Clone, Copy, Debug)]
pub struct MeshPeerTable {
    local_node_id: u64,
    peers: [MeshPeer; MAX_MESH_PEERS],
}

impl MeshPeerTable {
    /// Initializes a peer table for `local_node_id`.
    pub const fn new(local_node_id: u64) -> Self {
        Self {
            local_node_id,
            peers: [MeshPeer::empty(); MAX_MESH_PEERS],
        }
    }

    /// Returns this node's mesh identifier.
    #[inline]
    pub const fn local_node_id(&self) -> u64 {
        self.local_node_id
    }

    /// Inserts or refreshes a peer seen via a valid `0xAB80` frame.
    pub fn upsert_peer(
        &mut self,
        node_id: u64,
        arch_mask: u16,
        seen_ns: u64,
    ) -> Result<(), MeshError> {
        if node_id == 0 || node_id == self.local_node_id {
            return Err(MeshError::InvalidNodeId);
        }
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_MESH_PEERS {
            if self.peers[i].active && self.peers[i].node_id == node_id {
                self.peers[i].arch_mask = arch_mask;
                self.peers[i].last_seen_ns = seen_ns;
                return Ok(());
            }
            if !self.peers[i].active && free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }
        let idx = free_idx.ok_or(MeshError::PeerTableFull)?;
        self.peers[idx] = MeshPeer {
            node_id,
            arch_mask,
            last_seen_ns: seen_ns,
            active: true,
        };
        Ok(())
    }

    /// Returns the number of active discovered peers.
    pub fn active_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < MAX_MESH_PEERS {
            if self.peers[i].active {
                count += 1;
            }
            i += 1;
        }
        count
    }
}

const _: [(); 24] = [(); size_of::<MeshFrameHeader>()];
const _: [(); 8] = [(); align_of::<MeshFrameHeader>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ab80_frames_and_tracks_peers() {
        let hdr = MeshFrameHeader {
            magic: MESH_MAGIC_AB80,
            version: MESH_PROTOCOL_VERSION,
            kind: MeshFrameKind::Beacon as u8,
            payload_len: 32,
            src_node_id: 0x101,
            dst_node_id: 0,
        };
        assert_eq!(hdr.validate(), Ok(MeshFrameKind::Beacon));

        let mut tbl = MeshPeerTable::new(0x001);
        assert_eq!(tbl.upsert_peer(0x101, 0b111, 5000), Ok(()));
        assert_eq!(tbl.active_count(), 1);
        assert_eq!(tbl.upsert_peer(0x101, 0b111, 9000), Ok(()));
        assert_eq!(tbl.active_count(), 1);
    }
}
