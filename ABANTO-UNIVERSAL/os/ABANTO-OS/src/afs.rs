// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (Independent Core 02 — `abanto-os.aos`)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **ABANTO Filing Store (AFS)** journaled namespace metadata engine.
//!
//! Built from scratch around `AbantoVfsNodeKind` (`DataStream`, `Catalog`, `Alias`,
//! `ServicePortal`, `SnapshotAnchor`) and generation-stamped commits — completely
//! original to ABANTO with zero foreign filesystem terminology.

use abanto_os_api::{AbantoVfsNodeKind, AbantoVfsNodeMeta, ABANTO_AFS_SUPER_MAGIC};

/// Maximum metadata nodes kept in the static AFS volume table.
pub const MAX_AFS_NODES: usize = 64;

/// Access flag allowing read access on an AFS node.
pub const AFS_ACCESS_READ: u16 = 1 << 0;
/// Access flag allowing mutation on an AFS node.
pub const AFS_ACCESS_WRITE: u16 = 1 << 1;
/// Access flag permitting code execution from a data stream.
pub const AFS_ACCESS_EXEC: u16 = 1 << 2;
/// Access flag marking a node as append-only journal storage.
pub const AFS_ACCESS_APPEND: u16 = 1 << 3;
/// Access flag locking a node immutable after snapshot commit.
pub const AFS_ACCESS_IMMUTABLE: u16 = 1 << 4;

/// Errors emitted by original AFS metadata operations.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfsError {
    /// Volume superblock signature did not match `ABANTO_AFS_SUPER_MAGIC`.
    InvalidVolumeMagic = 1,
    /// Node kind discriminant was unrecognized.
    InvalidNodeKind = 2,
    /// Volume metadata table has no free slots.
    TableFull = 3,
    /// Requested node identifier was not found.
    NodeMissing = 4,
    /// Node is locked immutable or lacks write access.
    MutationForbidden = 5,
}

/// Fixed-size AFS volume header verified at mount time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AfsVolumeHeader {
    /// Must equal `ABANTO_AFS_SUPER_MAGIC` ("AFS9").
    pub magic: u64,
    /// Active monotonic journal generation across the volume.
    pub committed_gen: u64,
    /// Root catalog identifier.
    pub root_catalog_id: u64,
}

/// Parses a raw node kind into [`AbantoVfsNodeKind`].
pub const fn parse_node_kind(raw: u16) -> Result<AbantoVfsNodeKind, AfsError> {
    match raw {
        1 => Ok(AbantoVfsNodeKind::DataStream),
        2 => Ok(AbantoVfsNodeKind::Catalog),
        3 => Ok(AbantoVfsNodeKind::Alias),
        4 => Ok(AbantoVfsNodeKind::ServicePortal),
        5 => Ok(AbantoVfsNodeKind::SnapshotAnchor),
        _ => Err(AfsError::InvalidNodeKind),
    }
}

/// Zero-heap in-memory AFS metadata store with journal generation tracking.
#[derive(Clone, Copy, Debug)]
pub struct AfsStore {
    header: AfsVolumeHeader,
    nodes: [AbantoVfsNodeMeta; MAX_AFS_NODES],
    occupied: [bool; MAX_AFS_NODES],
    next_node_id: u64,
}

impl AfsStore {
    /// Initializes a fresh AFS volume anchored by a root [`AbantoVfsNodeKind::Catalog`].
    pub fn format(header: AfsVolumeHeader, created_ns: u64) -> Result<Self, AfsError> {
        if header.magic != ABANTO_AFS_SUPER_MAGIC {
            return Err(AfsError::InvalidVolumeMagic);
        }
        let mut nodes = [AbantoVfsNodeMeta {
            node_id: 0,
            byte_size: 0,
            created_ns: 0,
            modified_ns: 0,
            journal_gen: 0,
            kind: 0,
            access_flags: 0,
            reserved: 0,
        }; MAX_AFS_NODES];
        let mut occupied = [false; MAX_AFS_NODES];
        nodes[0] = AbantoVfsNodeMeta {
            node_id: header.root_catalog_id,
            byte_size: 0,
            created_ns,
            modified_ns: created_ns,
            journal_gen: header.committed_gen,
            kind: AbantoVfsNodeKind::Catalog as u16,
            access_flags: AFS_ACCESS_READ | AFS_ACCESS_WRITE,
            reserved: 0,
        };
        occupied[0] = true;
        Ok(Self {
            header,
            nodes,
            occupied,
            next_node_id: header.root_catalog_id.saturating_add(1),
        })
    }

    /// Returns the current committed journal generation.
    #[inline]
    pub const fn committed_gen(&self) -> u64 {
        self.header.committed_gen
    }

    /// Allocates and commits a new AFS node with monotonic journal generation.
    pub fn create_node(
        &mut self,
        kind: AbantoVfsNodeKind,
        access_flags: u16,
        byte_size: u64,
        now_ns: u64,
    ) -> Result<u64, AfsError> {
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_AFS_NODES {
            if !self.occupied[i] {
                free_idx = Some(i);
                break;
            }
            i += 1;
        }
        let idx = free_idx.ok_or(AfsError::TableFull)?;
        let node_id = self.next_node_id;
        self.next_node_id = self.next_node_id.saturating_add(1);
        let next_gen = self.header.committed_gen.saturating_add(1);
        self.header.committed_gen = next_gen;
        self.nodes[idx] = AbantoVfsNodeMeta {
            node_id,
            byte_size,
            created_ns: now_ns,
            modified_ns: now_ns,
            journal_gen: next_gen,
            kind: kind as u16,
            access_flags,
            reserved: 0,
        };
        self.occupied[idx] = true;
        Ok(node_id)
    }

    /// Updates a mutable node's byte length and advances the journal generation.
    pub fn commit_size(
        &mut self,
        node_id: u64,
        new_size: u64,
        now_ns: u64,
    ) -> Result<u64, AfsError> {
        let mut i = 0usize;
        while i < MAX_AFS_NODES {
            if self.occupied[i] && self.nodes[i].node_id == node_id {
                let flags = self.nodes[i].access_flags;
                if (flags & AFS_ACCESS_IMMUTABLE) != 0 || (flags & AFS_ACCESS_WRITE) == 0 {
                    return Err(AfsError::MutationForbidden);
                }
                let next_gen = self.header.committed_gen.saturating_add(1);
                self.header.committed_gen = next_gen;
                self.nodes[i].byte_size = new_size;
                self.nodes[i].modified_ns = now_ns;
                self.nodes[i].journal_gen = next_gen;
                return Ok(next_gen);
            }
            i += 1;
        }
        Err(AfsError::NodeMissing)
    }

    /// Locks a node permanently immutable and records a snapshot generation.
    pub fn freeze_snapshot(&mut self, node_id: u64, now_ns: u64) -> Result<u64, AfsError> {
        let mut i = 0usize;
        while i < MAX_AFS_NODES {
            if self.occupied[i] && self.nodes[i].node_id == node_id {
                let next_gen = self.header.committed_gen.saturating_add(1);
                self.header.committed_gen = next_gen;
                self.nodes[i].access_flags |= AFS_ACCESS_IMMUTABLE;
                self.nodes[i].access_flags &= !AFS_ACCESS_WRITE;
                self.nodes[i].modified_ns = now_ns;
                self.nodes[i].journal_gen = next_gen;
                return Ok(next_gen);
            }
            i += 1;
        }
        Err(AfsError::NodeMissing)
    }

    /// Inspects metadata for `node_id`.
    pub fn inspect(&self, node_id: u64) -> Option<AbantoVfsNodeMeta> {
        let mut i = 0usize;
        while i < MAX_AFS_NODES {
            if self.occupied[i] && self.nodes[i].node_id == node_id {
                return Some(self.nodes[i]);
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
    fn journals_mutations_and_locks_snapshot_immutable() {
        let hdr = AfsVolumeHeader {
            magic: ABANTO_AFS_SUPER_MAGIC,
            committed_gen: 1,
            root_catalog_id: 1,
        };
        let mut store = AfsStore::format(hdr, 100).expect("valid afs format");
        let stream_id = store
            .create_node(
                AbantoVfsNodeKind::DataStream,
                AFS_ACCESS_READ | AFS_ACCESS_WRITE,
                128,
                200,
            )
            .expect("node created");
        assert_eq!(store.commit_size(stream_id, 512, 300), Ok(3));
        assert_eq!(store.freeze_snapshot(stream_id, 400), Ok(4));
        assert_eq!(
            store.commit_size(stream_id, 1024, 500),
            Err(AfsError::MutationForbidden)
        );
    }
}
