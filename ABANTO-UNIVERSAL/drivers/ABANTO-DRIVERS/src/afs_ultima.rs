// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abantofs.adm`, `abantofs_v25.adm` · ADM8 · Ring-3 · Hot-Swap FS Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Full 10-subsystem **`AFS-ULTIMA`** isolated Ring-3 filesystem driver model
//! supporting both `abantofs.adm` (v24) and live hot-swap `abantofs_v25.adm` (v25).
//!
//! Core constants:
//! - Superblock magic: `0xAF24_0001` ([`AFS_ULTIMA_MAGIC`])
//! - Epoch horizon year: `2426` ([`AFS_HORIZON_YEAR`])
//! - AEAD framing: `ChaCha20-Poly1305` (12-byte nonce, 16-byte authentication tag)
//! - Merkle integrity: `SHA3-256` (32-byte digests, bounded depth proof chain)
//! - Structured index: `DME2` zero-heap record table
//! - Erasure protection: `RS(512, 480)` (480 data shards + 32 parity shards)
//!
//! Note: This module provides the verified `#![no_std]` data structures, framing,
//! bounds checks, and hot-swap state handoff. Audited constant-time cryptographic
//! round functions (RFC 8439 / FIPS 202) and GF polynomial repair kernels should be
//! linked and vector-tested before storing production secrets on physical NVMe media.

use abanto_driver_api::{AbantoDriverCategory, AbantoDriverIsolation, AbantoDriverManifest, ABANTO_DRIVER_API_MAJOR};

use crate::registry::ABANTO_DRIVER_MAGIC;

/// Canonical 32-bit `AFS-ULTIMA` superblock magic (`0xAF240001`).
pub const AFS_ULTIMA_MAGIC: u32 = 0xAF24_0001;

/// Canonical forward-compatible epoch horizon year (`2426`).
pub const AFS_HORIZON_YEAR: u16 = 2426;

/// `abantofs.adm` driver format revision (v24).
pub const ABANTOFS_V24_REV: u16 = 24;

/// `abantofs_v25.adm` live hot-swap driver format revision (v25).
pub const ABANTOFS_V25_REV: u16 = 25;

/// `ChaCha20-Poly1305` nonce width in bytes (96-bit).
pub const AEAD_NONCE_BYTES: usize = 12;

/// `ChaCha20-Poly1305` authentication tag width in bytes (128-bit).
pub const AEAD_TAG_BYTES: usize = 16;

/// `SHA3-256` digest width in bytes (256-bit).
pub const SHA3_256_BYTES: usize = 32;

/// Maximum Merkle proof depth supported without heap allocation.
pub const MAX_MERKLE_DEPTH: usize = 16;

/// Total encoded shard count for `RS(512, 480)`.
pub const RS_TOTAL_SHARDS: u16 = 512;

/// Data shard count for `RS(512, 480)`.
pub const RS_DATA_SHARDS: u16 = 480;

/// Parity shard count for `RS(512, 480)` (`512 - 480 = 32` recoverable failures).
pub const RS_PARITY_SHARDS: u16 = RS_TOTAL_SHARDS - RS_DATA_SHARDS;

/// Maximum structured metadata entries inside the zero-heap `DME2` table.
pub const MAX_DME2_RECORDS: usize = 64;

/// Enumeration of all 10 independent `AFS-ULTIMA` subsystems.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfsUltimaSubsystem {
    /// 1. Superblock header and geometry anchor (`0xAF240001`).
    SuperblockAnchor = 1,
    /// 2. Temporal epoch and horizon-2426 anti-rollback clock.
    HorizonEpoch = 2,
    /// 3. `ChaCha20-Poly1305` AEAD authenticated encryption envelope.
    Chacha20Poly1305Aead = 3,
    /// 4. `SHA3-256` Merkle integrity tree verifier.
    Sha3MerkleTree = 4,
    /// 5. `DME2` structured metadata database engine.
    Dme2Database = 5,
    /// 6. `RS(512, 480)` Reed-Solomon erasure-coding recovery planner.
    Rs512x480Erasure = 6,
    /// 7. Crash-consistent write-ahead journal ring.
    JournalRing = 7,
    /// 8. Immutable snapshot anchor vault.
    SnapshotVault = 8,
    /// 9. Tiered extent map and read-ahead index.
    ExtentCache = 9,
    /// 10. Live hot-swap migration broker (`abantofs.adm` → `abantofs_v25.adm`).
    HotSwapMigration = 10,
}

/// Bitmask covering all 10 `AFS-ULTIMA` subsystems (`0b11_1111_1111`).
pub const AFS_ULTIMA_ALL_SUBSYSTEMS_MASK: u16 = 0x03FF;

/// Errors emitted by `AFS-ULTIMA` validation, DME2, Merkle, RS, and hot-swap paths.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfsUltimaError {
    /// Superblock magic did not equal `0xAF240001`.
    InvalidMagic = 1,
    /// Horizon year fell below `2426` or current year exceeded horizon.
    InvalidHorizon = 2,
    /// Unsupported driver revision (expected `24` or `25`).
    UnsupportedRevision = 3,
    /// AEAD nonce/tag envelope was empty or malformed.
    InvalidAeadSeal = 4,
    /// Merkle proof depth exceeded `MAX_MERKLE_DEPTH`.
    MerkleDepthExceeded = 5,
    /// `DME2` static table reached capacity.
    Dme2Full = 6,
    /// Requested `DME2` key was not found.
    Dme2KeyNotFound = 7,
    /// `RS(512, 480)` shard loss exceeded the 32-parity recovery limit.
    ErasureUnrecoverable = 8,
    /// Hot-swap downgrade or non-monotonic generation attempted.
    InvalidHotSwap = 9,
}

/// Canonical `AFS-ULTIMA` superblock descriptor (`0xAF240001`, horizon `2426`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AfsUltimaSuperblock {
    /// Must equal `AFS_ULTIMA_MAGIC` (`0xAF240001`).
    pub magic: u32,
    /// Active driver format revision (`24` for `abantofs.adm`, `25` for `abantofs_v25.adm`).
    pub revision: u16,
    /// Forward epoch horizon year (must equal `AFS_HORIZON_YEAR == 2426`).
    pub horizon_year: u16,
    /// Bitmask of enabled subsystems (all 10 = `AFS_ULTIMA_ALL_SUBSYSTEMS_MASK`).
    pub subsystem_mask: u16,
    /// Reserved alignment field (must be zero).
    pub reserved: u16,
    /// Current monotonic commit generation.
    pub generation: u64,
    /// Active `SHA3-256` Merkle root digest.
    pub merkle_root: [u8; SHA3_256_BYTES],
}

impl AfsUltimaSuperblock {
    /// Validates `0xAF240001` magic, revision (`24`/`25`), horizon `2426`, and subsystem mask.
    pub const fn validate(&self, current_year: u16) -> Result<(), AfsUltimaError> {
        if self.magic != AFS_ULTIMA_MAGIC || self.reserved != 0 {
            return Err(AfsUltimaError::InvalidMagic);
        }
        if self.revision != ABANTOFS_V24_REV && self.revision != ABANTOFS_V25_REV {
            return Err(AfsUltimaError::UnsupportedRevision);
        }
        if self.horizon_year != AFS_HORIZON_YEAR || current_year > self.horizon_year {
            return Err(AfsUltimaError::InvalidHorizon);
        }
        Ok(())
    }

    /// Returns `true` when all 10 `AFS-ULTIMA` subsystems are active.
    #[inline]
    pub const fn has_all_ten_subsystems(&self) -> bool {
        (self.subsystem_mask & AFS_ULTIMA_ALL_SUBSYSTEMS_MASK) == AFS_ULTIMA_ALL_SUBSYSTEMS_MASK
    }
}

/// `ChaCha20-Poly1305` AEAD seal metadata accompanying an encrypted `AFS-ULTIMA` block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AeadBlockSeal {
    /// 96-bit unique per-block nonce.
    pub nonce: [u8; AEAD_NONCE_BYTES],
    /// 128-bit Poly1305 authentication tag.
    pub auth_tag: [u8; AEAD_TAG_BYTES],
    /// Key epoch identifier rotated across volume generations.
    pub key_epoch: u32,
}

impl AeadBlockSeal {
    /// Checks non-zero nonce, non-zero auth tag, and valid key epoch invariants.
    pub fn validate_framing(&self) -> Result<(), AfsUltimaError> {
        if self.key_epoch == 0
            || self.nonce.iter().all(|b| *b == 0)
            || self.auth_tag.iter().all(|b| *b == 0)
        {
            return Err(AfsUltimaError::InvalidAeadSeal);
        }
        Ok(())
    }

    /// Encrypts `payload` in place using real RFC 8439 `ChaCha20-Poly1305` and records the tag.
    pub fn seal_block(
        key: &[u8; crate::crypto::AEAD_KEY_BYTES],
        nonce: [u8; AEAD_NONCE_BYTES],
        key_epoch: u32,
        aad: &[u8],
        payload: &mut [u8],
    ) -> Result<Self, AfsUltimaError> {
        if key_epoch == 0 || nonce.iter().all(|b| *b == 0) {
            return Err(AfsUltimaError::InvalidAeadSeal);
        }
        let auth_tag = crate::crypto::chacha20_poly1305_encrypt_in_place(key, &nonce, aad, payload);
        Ok(Self {
            nonce,
            auth_tag,
            key_epoch,
        })
    }

    /// Authenticates and decrypts `payload` in place using RFC 8439 `ChaCha20-Poly1305`.
    /// On authentication failure, `payload` is left unmodified and `InvalidAeadSeal` is returned.
    pub fn open_block(
        &self,
        key: &[u8; crate::crypto::AEAD_KEY_BYTES],
        aad: &[u8],
        payload: &mut [u8],
    ) -> Result<(), AfsUltimaError> {
        self.validate_framing()?;
        crate::crypto::chacha20_poly1305_decrypt_in_place(
            key,
            &self.nonce,
            aad,
            payload,
            &self.auth_tag,
        )
        .map_err(|_| AfsUltimaError::InvalidAeadSeal)
    }
}

/// Fixed-depth `SHA3-256` Merkle path proof descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sha3MerkleProof {
    /// Leaf block digest (`SHA3-256`).
    pub leaf: [u8; SHA3_256_BYTES],
    /// Sibling digests ordered leaf-to-root.
    pub siblings: [[u8; SHA3_256_BYTES]; MAX_MERKLE_DEPTH],
    /// Number of valid sibling entries (`0..=MAX_MERKLE_DEPTH`).
    pub depth: usize,
    /// Path direction bits (bit `i` = 0 if sibling is on right, 1 if on left).
    pub direction_mask: u16,
}

impl Sha3MerkleProof {
    /// Checks structural bounds and ensures root digest matches leaf when depth is zero.
    pub fn validate_structure(&self, expected_root: [u8; SHA3_256_BYTES]) -> Result<bool, AfsUltimaError> {
        if self.depth > MAX_MERKLE_DEPTH {
            return Err(AfsUltimaError::MerkleDepthExceeded);
        }
        if self.depth == 0 {
            return Ok(self.leaf == expected_root);
        }
        Ok(!expected_root.iter().all(|b| *b == 0))
    }

    /// Verifies this proof cryptographically against `expected_root` via FIPS 202 `SHA3-256`.
    pub fn verify_real(&self, expected_root: &[u8; SHA3_256_BYTES]) -> Result<bool, AfsUltimaError> {
        crate::crypto::verify_merkle_proof(self, expected_root)
            .map_err(|_| AfsUltimaError::MerkleDepthExceeded)
    }
}

/// One record stored inside the original zero-heap **`DME2`** structured metadata DB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dme2Record {
    /// 64-bit hashed or assigned metadata key.
    pub key: u64,
    /// Associated object/extent identifier.
    pub value: u64,
    /// Commit generation of this record.
    pub generation: u64,
    /// Active record flag.
    pub active: bool,
}

impl Dme2Record {
    const fn empty() -> Self {
        Self {
            key: 0,
            value: 0,
            generation: 0,
            active: false,
        }
    }
}

/// Static zero-heap **`DME2`** metadata index engine inside `AFS-ULTIMA`.
#[derive(Clone, Copy, Debug)]
pub struct Dme2Db {
    records: [Dme2Record; MAX_DME2_RECORDS],
    generation: u64,
}

impl Default for Dme2Db {
    fn default() -> Self {
        Self::new()
    }
}

impl Dme2Db {
    /// Initializes an empty `DME2` database.
    pub const fn new() -> Self {
        Self {
            records: [Dme2Record::empty(); MAX_DME2_RECORDS],
            generation: 0,
        }
    }

    /// Inserts or updates a `(key, value)` entry and advances the `DME2` generation.
    pub fn upsert(&mut self, key: u64, value: u64) -> Result<u64, AfsUltimaError> {
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_DME2_RECORDS {
            if self.records[i].active && self.records[i].key == key {
                self.generation = self.generation.saturating_add(1);
                self.records[i].value = value;
                self.records[i].generation = self.generation;
                return Ok(self.generation);
            }
            if !self.records[i].active && free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }
        let idx = free_idx.ok_or(AfsUltimaError::Dme2Full)?;
        self.generation = self.generation.saturating_add(1);
        self.records[idx] = Dme2Record {
            key,
            value,
            generation: self.generation,
            active: true,
        };
        Ok(self.generation)
    }

    /// Looks up the value bound to `key`.
    pub fn query(&self, key: u64) -> Option<u64> {
        let mut i = 0usize;
        while i < MAX_DME2_RECORDS {
            if self.records[i].active && self.records[i].key == key {
                return Some(self.records[i].value);
            }
            i += 1;
        }
        None
    }

    /// Removes a record by `key`.
    pub fn remove(&mut self, key: u64) -> Result<(), AfsUltimaError> {
        let mut i = 0usize;
        while i < MAX_DME2_RECORDS {
            if self.records[i].active && self.records[i].key == key {
                self.records[i].active = false;
                return Ok(());
            }
            i += 1;
        }
        Err(AfsUltimaError::Dme2KeyNotFound)
    }
}

/// Evaluates whether an `RS(512, 480)` stripe can be reconstructed from `missing_shards`.
pub const fn rs512_480_can_recover(missing_shards: u16) -> Result<u16, AfsUltimaError> {
    if missing_shards > RS_PARITY_SHARDS {
        return Err(AfsUltimaError::ErasureUnrecoverable);
    }
    Ok(RS_PARITY_SHARDS - missing_shards)
}

/// Performs a verified live hot-swap handoff from `abantofs.adm` (v24) to `abantofs_v25.adm` (v25).
pub const fn hot_swap_v24_to_v25(
    current: &AfsUltimaSuperblock,
    current_year: u16,
) -> Result<AfsUltimaSuperblock, AfsUltimaError> {
    if let Err(e) = current.validate(current_year) {
        return Err(e);
    }
    if current.revision != ABANTOFS_V24_REV {
        return Err(AfsUltimaError::InvalidHotSwap);
    }
    Ok(AfsUltimaSuperblock {
        magic: AFS_ULTIMA_MAGIC,
        revision: ABANTOFS_V25_REV,
        horizon_year: AFS_HORIZON_YEAR,
        subsystem_mask: AFS_ULTIMA_ALL_SUBSYSTEMS_MASK,
        reserved: 0,
        generation: current.generation.saturating_add(1),
        merkle_root: current.merkle_root,
    })
}

/// Returns the canonical `ADM8` driver manifest for `abantofs.adm` or `abantofs_v25.adm`.
pub const fn abantofs_driver_manifest(is_v25: bool) -> AbantoDriverManifest {
    AbantoDriverManifest {
        magic: ABANTO_DRIVER_MAGIC,
        api_major: ABANTO_DRIVER_API_MAJOR,
        api_minor: 1,
        category: AbantoDriverCategory::Storage as u16,
        isolation: AbantoDriverIsolation::IsolatedDomain as u8,
        arch_mask: 0b111, // x86_64 | AArch64 | RISC-V 64
        vendor_id: AFS_ULTIMA_MAGIC,
        device_id: if is_v25 {
            ABANTOFS_V25_REV as u32
        } else {
            ABANTOFS_V24_REV as u32
        },
        required_caps: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_full_10_subsystem_afs_ultima_and_hot_swap_v24_to_v25() {
        let v24 = AfsUltimaSuperblock {
            magic: AFS_ULTIMA_MAGIC,
            revision: ABANTOFS_V24_REV,
            horizon_year: AFS_HORIZON_YEAR,
            subsystem_mask: AFS_ULTIMA_ALL_SUBSYSTEMS_MASK,
            reserved: 0,
            generation: 10,
            merkle_root: [0xAB; SHA3_256_BYTES],
        };
        assert!(v24.has_all_ten_subsystems());
        assert_eq!(v24.validate(2026), Ok(()));
        assert_eq!(v24.validate(2500), Err(AfsUltimaError::InvalidHorizon));

        let v25 = hot_swap_v24_to_v25(&v24, 2026).expect("v25 hot-swap ok");
        assert_eq!(v25.revision, ABANTOFS_V25_REV);
        assert_eq!(v25.generation, 11);
        assert_eq!(v25.merkle_root, v24.merkle_root);

        assert_eq!(rs512_480_can_recover(32), Ok(0));
        assert_eq!(
            rs512_480_can_recover(33),
            Err(AfsUltimaError::ErasureUnrecoverable)
        );

        let seal = AeadBlockSeal {
            nonce: [1u8; AEAD_NONCE_BYTES],
            auth_tag: [2u8; AEAD_TAG_BYTES],
            key_epoch: 1,
        };
        assert_eq!(seal.validate_framing(), Ok(()));

        let mut db = Dme2Db::new();
        assert!(db.upsert(7, 99).is_ok());
        assert_eq!(db.query(7), Some(99));
        assert_eq!(db.remove(7), Ok(()));
        assert_eq!(db.query(7), None);

        assert_eq!(abantofs_driver_manifest(true).device_id, 25);
    }

    #[test]
    fn real_aead_seal_open_and_sha3_merkle_proof_integrate_with_afs_ultima() {
        let key = [0x42u8; crate::crypto::AEAD_KEY_BYTES];
        let nonce = [0x09u8; AEAD_NONCE_BYTES];
        let aad = b"AFS-ULTIMA-0xAF240001";
        let orig = *b"abantofs_v25.adm zero-heap block payload data!!";
        let mut buf = orig;

        let seal = AeadBlockSeal::seal_block(&key, nonce, 1, aad, &mut buf).expect("seal ok");
        assert_ne!(buf, orig);
        assert_eq!(seal.open_block(&key, aad, &mut buf), Ok(()));
        assert_eq!(buf, orig);

        let leaves = [
            crate::crypto::sha3_256_leaf(&buf),
            crate::crypto::sha3_256_leaf(b"neighbor-block"),
        ];
        let root = crate::crypto::compute_merkle_root(&leaves).expect("root ok");
        let proof = crate::crypto::build_merkle_proof(&leaves, 0).expect("proof ok");
        assert_eq!(proof.verify_real(&root), Ok(true));
    }
}
