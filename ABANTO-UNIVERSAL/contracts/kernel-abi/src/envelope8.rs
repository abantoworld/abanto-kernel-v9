// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Contract: abanto-kernel-abi — Original 32-Byte Canonical Artifact Envelope Format
// Environment: #![no_std], zero unsafe, zero alloc

//! Original 32-byte canonical envelope header shared across all five independent
//! ABANTO binary artifact classes:
//!
//! - `AKB8`: Ring-0 universal kernel (`abanto-kernel.akb`)
//! - `AOS8`: Headless-capable Ring-3 operating system (`abanto-os.aos`)
//! - `AUI8`: GPU-native spatial GUI engine (`asutra-gui.aui`)
//! - `ADM8`: Isolated universal driver module (`abanto-driver.adm`)
//! - `AEP8`: Independent execution package / CLI / app (`abanto-app.aep`)
//!
//! Coexists cleanly alongside the 64-byte v1.1 `AbantoArtifactHeader` (`AKB1`/`AOS1`/`AUI1`)
//! without breaking any existing wire layout or consumer contract.

use core::mem::{align_of, size_of};

use crate::{AbantoKernelError, ABANTO_KERNEL_ABI_MAJOR};

/// Exact serialized byte width of [`AbantoEnvelope8`].
pub const ENVELOPE8_SIZE_BYTES: usize = 32;

/// Canonical envelope format version identifier.
pub const ENVELOPE8_FORMAT_VERSION: u16 = 8;

/// 4-byte magic tag for `abanto-kernel.akb` ("AKB8").
pub const MAGIC_AKB8: [u8; 4] = *b"AKB8";
/// 4-byte magic tag for `abanto-os.aos` ("AOS8").
pub const MAGIC_AOS8: [u8; 4] = *b"AOS8";
/// 4-byte magic tag for `asutra-gui.aui` ("AUI8").
pub const MAGIC_AUI8: [u8; 4] = *b"AUI8";
/// 4-byte magic tag for isolated driver modules ("ADM8").
pub const MAGIC_ADM8: [u8; 4] = *b"ADM8";
/// 4-byte magic tag for independent execution packages ("AEP8").
pub const MAGIC_AEP8: [u8; 4] = *b"AEP8";

/// Architecture mask bit for `x86_64`.
pub const ENV8_ARCH_X86_64: u16 = 1 << 0;
/// Architecture mask bit for `AArch64`.
pub const ENV8_ARCH_AARCH64: u16 = 1 << 1;
/// Architecture mask bit for `RISC-V 64`.
pub const ENV8_ARCH_RISCV64: u16 = 1 << 2;
/// Mask covering all three mandatory architectures (`x86_64 | AArch64 | RISC-V 64`).
pub const ENV8_ARCH_ALL: u16 = ENV8_ARCH_X86_64 | ENV8_ARCH_AARCH64 | ENV8_ARCH_RISCV64;

/// Flag indicating artifact supports headless operation with zero GUI layer.
pub const ENV8_FLAG_HEADLESS_OK: u16 = 1 << 0;
/// Flag indicating `AUI8` supports Direct Kernel attachment (Mode 4, zero OS layer).
pub const ENV8_FLAG_DIRECT_KERNEL: u16 = 1 << 1;
/// Flag indicating `AUI8` supports `AOS8` OS-integrated mode (Mode 3).
pub const ENV8_FLAG_OS_ADAPTER: u16 = 1 << 2;
/// Flag indicating position-independent Ring-3 payload layout.
pub const ENV8_FLAG_ISOLATED_PIE: u16 = 1 << 3;

/// Classification of the five canonical 32-byte ABANTO artifacts.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoArtifact8Kind {
    /// Ring-0 universal kernel (`AKB8`).
    KernelAkb8 = 1,
    /// Independent Ring-3 operating system (`AOS8`).
    OsAos8 = 2,
    /// Independent Ring-3 spatial graphical engine (`AUI8`).
    GuiAui8 = 3,
    /// Isolated universal driver module (`ADM8`).
    DriverAdm8 = 4,
    /// Independent execution package / CLI / application (`AEP8`).
    PackageAep8 = 5,
}

impl AbantoArtifact8Kind {
    /// Returns the canonical 4-byte magic associated with this artifact kind.
    #[inline]
    pub const fn magic(self) -> [u8; 4] {
        match self {
            Self::KernelAkb8 => MAGIC_AKB8,
            Self::OsAos8 => MAGIC_AOS8,
            Self::GuiAui8 => MAGIC_AUI8,
            Self::DriverAdm8 => MAGIC_ADM8,
            Self::PackageAep8 => MAGIC_AEP8,
        }
    }

    /// Parses a raw `u16` kind discriminant safely without unsafe casts.
    #[inline]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        match raw {
            1 => Some(Self::KernelAkb8),
            2 => Some(Self::OsAos8),
            3 => Some(Self::GuiAui8),
            4 => Some(Self::DriverAdm8),
            5 => Some(Self::PackageAep8),
            _ => None,
        }
    }

    /// Classifies an artifact kind from its 4-byte magic tag.
    #[inline]
    pub const fn from_magic(magic: [u8; 4]) -> Option<Self> {
        match magic {
            MAGIC_AKB8 => Some(Self::KernelAkb8),
            MAGIC_AOS8 => Some(Self::OsAos8),
            MAGIC_AUI8 => Some(Self::GuiAui8),
            MAGIC_ADM8 => Some(Self::DriverAdm8),
            MAGIC_AEP8 => Some(Self::PackageAep8),
            _ => None,
        }
    }

    /// Returns `true` when this artifact executes exclusively inside an isolated Ring-3 domain.
    #[inline]
    pub const fn is_ring3_isolated(self) -> bool {
        !matches!(self, Self::KernelAkb8)
    }
}

/// Packs `(abi_major, abi_minor)` into the 32-bit `abi_version` field.
#[inline]
pub const fn pack_abi_version(major: u16, minor: u16) -> u32 {
    ((minor as u32) << 16) | (major as u32)
}

/// Unpacks `(abi_major, abi_minor)` from `abi_version`.
#[inline]
pub const fn unpack_abi_version(packed: u32) -> (u16, u16) {
    ((packed & 0xFFFF) as u16, (packed >> 16) as u16)
}

/// Fixed 32-byte canonical envelope header for `AKB8`, `AOS8`, `AUI8`, `ADM8`, and `AEP8`.
///
/// Layout is strictly padding-free and little-endian wire-stable:
/// - `0..4`: `magic` (`[u8; 4]`)
/// - `4..6`: `format_version` (`u16`, must equal `8`)
/// - `6..8`: `arch_mask` (`u16`, non-empty subset of `ENV8_ARCH_ALL`)
/// - `8..10`: `kind` (`u16`, [`AbantoArtifact8Kind`])
/// - `10..12`: `flags` (`u16`, `ENV8_FLAG_*`)
/// - `12..16`: `abi_version` (`u32`, `(minor << 16) | major`)
/// - `16..24`: `payload_bytes` (`u64`, non-zero payload size following header)
/// - `24..28`: `seal_offset` (`u32`, offset to cryptographic seal block)
/// - `28..32`: `seal_bytes` (`u32`, non-zero length of cryptographic seal block)
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoEnvelope8 {
    /// 4-byte ASCII artifact signature (`AKB8`/`AOS8`/`AUI8`/`ADM8`/`AEP8`).
    pub magic: [u8; 4],
    /// Format version (`ENVELOPE8_FORMAT_VERSION == 8`).
    pub format_version: u16,
    /// Target architecture bitmask (`ENV8_ARCH_*`).
    pub arch_mask: u16,
    /// Artifact class discriminant ([`AbantoArtifact8Kind`]).
    pub kind: u16,
    /// Mode and isolation capability flags (`ENV8_FLAG_*`).
    pub flags: u16,
    /// Packed contract version `(abi_minor << 16) | abi_major`.
    pub abi_version: u32,
    /// Executable payload byte length starting immediately after the 32-byte header.
    pub payload_bytes: u64,
    /// Byte offset from start of image to the cryptographic signature/seal block.
    pub seal_offset: u32,
    /// Length in bytes of the cryptographic signature/seal block.
    pub seal_bytes: u32,
}

impl AbantoEnvelope8 {
    /// Constructs a canonical 32-byte envelope header with matching magic and kind.
    pub const fn new(
        kind: AbantoArtifact8Kind,
        arch_mask: u16,
        flags: u16,
        abi_minor: u16,
        payload_bytes: u64,
        seal_offset: u32,
        seal_bytes: u32,
    ) -> Self {
        Self {
            magic: kind.magic(),
            format_version: ENVELOPE8_FORMAT_VERSION,
            arch_mask,
            kind: kind as u16,
            flags,
            abi_version: pack_abi_version(ABANTO_KERNEL_ABI_MAJOR, abi_minor),
            payload_bytes,
            seal_offset,
            seal_bytes,
        }
    }

    /// Validates magic/kind pairing, format version, ABI major, architecture mask,
    /// and overflow-safe payload/seal bounds against `total_image_bytes`.
    pub const fn validate(&self, total_image_bytes: u64) -> Result<AbantoArtifact8Kind, AbantoKernelError> {
        let Some(kind_by_raw) = AbantoArtifact8Kind::from_raw(self.kind) else {
            return Err(AbantoKernelError::InvalidArgument);
        };
        let Some(kind_by_magic) = AbantoArtifact8Kind::from_magic(self.magic) else {
            return Err(AbantoKernelError::InvalidArgument);
        };
        if (kind_by_raw as u16) != (kind_by_magic as u16) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.format_version != ENVELOPE8_FORMAT_VERSION {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (self.arch_mask & ENV8_ARCH_ALL) == 0 || (self.arch_mask & !ENV8_ARCH_ALL) != 0 {
            return Err(AbantoKernelError::UnsupportedArch);
        }
        let (major, _minor) = unpack_abi_version(self.abi_version);
        if major != ABANTO_KERNEL_ABI_MAJOR {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.payload_bytes == 0 || self.seal_bytes == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let payload_end = match (ENVELOPE8_SIZE_BYTES as u64).checked_add(self.payload_bytes) {
            Some(v) => v,
            None => return Err(AbantoKernelError::InvalidArgument),
        };
        if payload_end > total_image_bytes || (self.seal_offset as u64) < payload_end {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let seal_end = match (self.seal_offset as u64).checked_add(self.seal_bytes as u64) {
            Some(v) => v,
            None => return Err(AbantoKernelError::InvalidArgument),
        };
        if seal_end > total_image_bytes {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(kind_by_raw)
    }

    /// Encodes the 32-byte header into canonical little-endian wire bytes (zero `unsafe`).
    pub const fn to_le_bytes(&self) -> [u8; ENVELOPE8_SIZE_BYTES] {
        let fv = self.format_version.to_le_bytes();
        let am = self.arch_mask.to_le_bytes();
        let k = self.kind.to_le_bytes();
        let fl = self.flags.to_le_bytes();
        let ab = self.abi_version.to_le_bytes();
        let pb = self.payload_bytes.to_le_bytes();
        let so = self.seal_offset.to_le_bytes();
        let sb = self.seal_bytes.to_le_bytes();
        [
            self.magic[0],
            self.magic[1],
            self.magic[2],
            self.magic[3],
            fv[0],
            fv[1],
            am[0],
            am[1],
            k[0],
            k[1],
            fl[0],
            fl[1],
            ab[0],
            ab[1],
            ab[2],
            ab[3],
            pb[0],
            pb[1],
            pb[2],
            pb[3],
            pb[4],
            pb[5],
            pb[6],
            pb[7],
            so[0],
            so[1],
            so[2],
            so[3],
            sb[0],
            sb[1],
            sb[2],
            sb[3],
        ]
    }

    /// Decodes a canonical little-endian 32-byte header from raw bytes (zero `unsafe`).
    pub const fn from_le_bytes(b: [u8; ENVELOPE8_SIZE_BYTES]) -> Self {
        Self {
            magic: [b[0], b[1], b[2], b[3]],
            format_version: u16::from_le_bytes([b[4], b[5]]),
            arch_mask: u16::from_le_bytes([b[6], b[7]]),
            kind: u16::from_le_bytes([b[8], b[9]]),
            flags: u16::from_le_bytes([b[10], b[11]]),
            abi_version: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            payload_bytes: u64::from_le_bytes([
                b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23],
            ]),
            seal_offset: u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
            seal_bytes: u32::from_le_bytes([b[28], b[29], b[30], b[31]]),
        }
    }
}

// Compile-time exact 32-byte, 8-byte-aligned wire layout locks.
const _: [(); 32] = [(); size_of::<AbantoEnvelope8>()];
const _: [(); 8] = [(); align_of::<AbantoEnvelope8>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_all_five_canonical_32byte_envelopes() {
        let kinds = [
            AbantoArtifact8Kind::KernelAkb8,
            AbantoArtifact8Kind::OsAos8,
            AbantoArtifact8Kind::GuiAui8,
            AbantoArtifact8Kind::DriverAdm8,
            AbantoArtifact8Kind::PackageAep8,
        ];
        for kind in kinds {
            let env = AbantoEnvelope8::new(
                kind,
                ENV8_ARCH_ALL,
                ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE,
                1,
                4096,
                32 + 4096,
                64,
            );
            let wire = env.to_le_bytes();
            assert_eq!(wire.len(), 32);
            let decoded = AbantoEnvelope8::from_le_bytes(wire);
            assert_eq!(decoded, env);
            assert_eq!(decoded.validate(32 + 4096 + 64), Ok(kind));
            assert_eq!(decoded.validate(32 + 4096 + 32), Err(AbantoKernelError::InvalidArgument));
        }

        // Magic/kind mismatch must be rejected.
        let mut mismatch = AbantoEnvelope8::new(
            AbantoArtifact8Kind::KernelAkb8,
            ENV8_ARCH_X86_64,
            0,
            1,
            128,
            160,
            64,
        );
        mismatch.magic = MAGIC_AUI8;
        assert_eq!(mismatch.validate(256), Err(AbantoKernelError::InvalidArgument));
    }
}
