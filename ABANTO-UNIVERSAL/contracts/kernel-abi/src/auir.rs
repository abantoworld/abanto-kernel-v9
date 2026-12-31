// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Contract: abanto-kernel-abi — AUIR (`Abanto-UIR`, `target_arch = 0xFFFF`)
// Environment: #![no_std], zero unsafe, zero alloc

//! Canonical architecture-independent **Abanto-UIR (`AUIR`, `target_arch = 0xFFFF`)**
//! universal binary container contract.
//!
//! Enables a single `abanto-os.aos`, `asutra-gui.aui`, `*.adm`, or `*.aep` file to
//! target every supported CPU (`x86_64`, `AArch64`, `RISC-V 64`) without distributing
//! separate per-architecture files on disk.

use core::mem::{align_of, size_of};

use crate::AbantoKernelError;

/// Canonical 4-byte magic tag anchoring an `AUIR` container ("AUIR").
pub const AUIR_MAGIC: [u8; 4] = *b"AUIR";

/// Current `AUIR` container format version.
pub const AUIR_FORMAT_VERSION: u16 = 1;

/// Architecture-independent universal target marker (`0xFFFF`).
pub const AUIR_TARGET_ARCH_UNIVERSAL: u16 = 0xFFFF;

/// Fixed byte size of [`AuirHeader`].
pub const AUIR_HEADER_BYTES: usize = 32;

/// Fixed byte size of [`AuirSectionEntry`].
pub const AUIR_SECTION_ENTRY_BYTES: usize = 24;

/// Flag bit indicating an embedded architecture-independent IR section (`0xFFFF`).
pub const AUIR_FLAG_HAS_UNIVERSAL_IR: u16 = 1 << 0;

/// Logical section classification inside an `AUIR` universal container.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuirSectionKind {
    /// Architecture-independent IR payload (`arch_id = 0xFFFF`).
    UniversalIr = 1,
    /// Pre-lowered native host-CPU ELF64 slice bound zero-copy by `abanto-bridge`.
    NativeSlice = 2,
    /// Structured capability/driver manifest metadata.
    Manifest = 3,
}

/// Fixed 32-byte header prefixed to every universal `AUIR` (`0xFFFF`) artifact.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuirHeader {
    /// Must equal [`AUIR_MAGIC`].
    pub magic: [u8; 4],
    /// Container format version ([`AUIR_FORMAT_VERSION`]).
    pub version: u16,
    /// Must equal [`AUIR_TARGET_ARCH_UNIVERSAL`] (`0xFFFF`).
    pub target_arch: u16,
    /// Canonical `AbantoArtifact8Kind` numeric tag (`2=AOS8`, `3=AUI8`, `4=ADM8`, `5=AEP8`).
    pub kind: u16,
    /// Container feature flags (`AUIR_FLAG_*`).
    pub flags: u16,
    /// Packed ABI version `(major << 16) | minor`.
    pub abi_version: u32,
    /// Number of [`AuirSectionEntry`] records immediately following this header.
    pub section_count: u32,
    /// Reserved alignment padding (must be zero).
    pub reserved: u32,
    /// Total byte length of the `AUIR` container including header, directory, and payloads.
    pub payload_bytes: u32,
    /// IEEE CRC-32 computed over `[0..payload_bytes]` with bytes `28..32` zeroed.
    pub crc32: u32,
}

/// Fixed 24-byte section directory record inside an `AUIR` universal container.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuirSectionEntry {
    /// `0xFFFF` for pure universal IR, or `1=x86_64`, `2=aarch64`, `3=riscv64` for a native slice.
    pub arch_id: u16,
    /// Section role ([`AuirSectionKind`]).
    pub section_kind: u16,
    /// Reserved padding (must be zero).
    pub reserved: u32,
    /// Byte offset from the start of the `AUIR` container.
    pub offset: u64,
    /// Section payload length in bytes.
    pub size: u64,
}

const _: [(); AUIR_HEADER_BYTES] = [(); size_of::<AuirHeader>()];
const _: [(); 8] = [(); align_of::<AuirHeader>()];
const _: [(); AUIR_SECTION_ENTRY_BYTES] = [(); size_of::<AuirSectionEntry>()];
const _: [(); 8] = [(); align_of::<AuirSectionEntry>()];

impl AuirHeader {
    /// Decodes a little-endian 32-byte header slice.
    pub const fn from_le_bytes(b: [u8; AUIR_HEADER_BYTES]) -> Self {
        Self {
            magic: [b[0], b[1], b[2], b[3]],
            version: u16::from_le_bytes([b[4], b[5]]),
            target_arch: u16::from_le_bytes([b[6], b[7]]),
            kind: u16::from_le_bytes([b[8], b[9]]),
            flags: u16::from_le_bytes([b[10], b[11]]),
            abi_version: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            section_count: u32::from_le_bytes([b[16], b[17], b[18], b[19]]),
            reserved: u32::from_le_bytes([b[20], b[21], b[22], b[23]]),
            payload_bytes: u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
            crc32: u32::from_le_bytes([b[28], b[29], b[30], b[31]]),
        }
    }

    /// Validates magic, version, `target_arch == 0xFFFF`, reserved zeroing, and bounds.
    pub const fn validate(&self, container_len: usize) -> Result<(), AbantoKernelError> {
        if self.magic[0] != AUIR_MAGIC[0]
            || self.magic[1] != AUIR_MAGIC[1]
            || self.magic[2] != AUIR_MAGIC[2]
            || self.magic[3] != AUIR_MAGIC[3]
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.version != AUIR_FORMAT_VERSION
            || self.target_arch != AUIR_TARGET_ARCH_UNIVERSAL
            || self.reserved != 0
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.kind < 2 || self.kind > 5 || self.section_count == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let total = self.payload_bytes as usize;
        if total < AUIR_HEADER_BYTES || total > container_len {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(())
    }
}

impl AuirSectionEntry {
    /// Decodes a little-endian 24-byte section directory record.
    pub const fn from_le_bytes(b: [u8; AUIR_SECTION_ENTRY_BYTES]) -> Self {
        Self {
            arch_id: u16::from_le_bytes([b[0], b[1]]),
            section_kind: u16::from_le_bytes([b[2], b[3]]),
            reserved: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            offset: u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]),
            size: u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]),
        }
    }
}

/// Computes IEEE CRC-32 over an `AUIR` container while treating bytes `28..32` as zero.
pub fn auir_crc32_with_zeroed_field(container: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut idx = 0usize;
    while idx < container.len() {
        let byte = if (28..32).contains(&idx) {
            0
        } else {
            container[idx]
        };
        crc ^= byte as u32;
        let mut bit = 0u8;
        while bit < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        idx += 1;
    }
    !crc
}

/// Validates an `AUIR` (`0xFFFF`) container (including CRC-32) and resolves either the
/// zero-copy native slice matching `host_arch_id` or the universal IR section (`0xFFFF`).
pub fn resolve_auir_section(
    container: &[u8],
    host_arch_id: u16,
) -> Result<(AuirHeader, AuirSectionEntry, &[u8]), AbantoKernelError> {
    if container.len() < AUIR_HEADER_BYTES {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let mut hraw = [0u8; AUIR_HEADER_BYTES];
    let mut hi = 0usize;
    while hi < AUIR_HEADER_BYTES {
        hraw[hi] = container[hi];
        hi += 1;
    }
    let hdr = AuirHeader::from_le_bytes(hraw);
    hdr.validate(container.len())?;

    let bounded = &container[..hdr.payload_bytes as usize];
    if auir_crc32_with_zeroed_field(bounded) != hdr.crc32 {
        return Err(AbantoKernelError::PermissionDenied);
    }

    let count = hdr.section_count as usize;
    let dir_end = AUIR_HEADER_BYTES
        .checked_add(count.checked_mul(AUIR_SECTION_ENTRY_BYTES).ok_or(AbantoKernelError::InvalidArgument)?)
        .ok_or(AbantoKernelError::InvalidArgument)?;
    if dir_end > bounded.len() {
        return Err(AbantoKernelError::InvalidArgument);
    }

    let mut fallback: Option<(AuirSectionEntry, &[u8])> = None;
    let mut idx = 0usize;
    while idx < count {
        let off = AUIR_HEADER_BYTES + idx * AUIR_SECTION_ENTRY_BYTES;
        let mut sraw = [0u8; AUIR_SECTION_ENTRY_BYTES];
        let mut si = 0usize;
        while si < AUIR_SECTION_ENTRY_BYTES {
            sraw[si] = bounded[off + si];
            si += 1;
        }
        let sec = AuirSectionEntry::from_le_bytes(sraw);
        if sec.reserved != 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let start = sec.offset as usize;
        let len = sec.size as usize;
        let end = start.checked_add(len).ok_or(AbantoKernelError::InvalidArgument)?;
        if end > bounded.len() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if sec.arch_id == host_arch_id && sec.section_kind == (AuirSectionKind::NativeSlice as u16) {
            return Ok((hdr, sec, &bounded[start..end]));
        }
        if sec.arch_id == AUIR_TARGET_ARCH_UNIVERSAL
            && sec.section_kind == (AuirSectionKind::UniversalIr as u16)
            && fallback.is_none()
        {
            fallback = Some((sec, &bounded[start..end]));
        }
        idx += 1;
    }

    match fallback {
        Some((sec, slice)) => Ok((hdr, sec, slice)),
        None => Err(AbantoKernelError::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_test_auir(target_arch: u16, native_arch: u16, payload: &[u8]) -> [u8; 96] {
        let mut buf = [0u8; 96];
        let sec_off = (AUIR_HEADER_BYTES + AUIR_SECTION_ENTRY_BYTES) as u64;
        let total = (sec_off as usize + payload.len()) as u32;
        buf[0..4].copy_from_slice(&AUIR_MAGIC);
        buf[4..6].copy_from_slice(&AUIR_FORMAT_VERSION.to_le_bytes());
        buf[6..8].copy_from_slice(&target_arch.to_le_bytes());
        buf[8..10].copy_from_slice(&2u16.to_le_bytes());
        buf[12..16].copy_from_slice(&0x0001_0001u32.to_le_bytes());
        buf[16..20].copy_from_slice(&1u32.to_le_bytes());
        buf[24..28].copy_from_slice(&total.to_le_bytes());

        let e = AUIR_HEADER_BYTES;
        buf[e..e + 2].copy_from_slice(&native_arch.to_le_bytes());
        let sk = if native_arch == AUIR_TARGET_ARCH_UNIVERSAL {
            AuirSectionKind::UniversalIr as u16
        } else {
            AuirSectionKind::NativeSlice as u16
        };
        buf[e + 2..e + 4].copy_from_slice(&sk.to_le_bytes());
        buf[e + 8..e + 16].copy_from_slice(&sec_off.to_le_bytes());
        buf[e + 16..e + 24].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        let s = sec_off as usize;
        buf[s..s + payload.len()].copy_from_slice(payload);
        let crc = auir_crc32_with_zeroed_field(&buf[..total as usize]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());
        buf
    }

    #[test]
    fn validates_universal_auir_0xffff_and_rejects_bad_target_or_crc() {
        let ok_buf = pack_test_auir(AUIR_TARGET_ARCH_UNIVERSAL, 1, b"X64NATIVE");
        let (hdr, sec, slice) = resolve_auir_section(&ok_buf, 1).expect("auir ok");
        assert_eq!(hdr.target_arch, 0xFFFF);
        assert_eq!(sec.arch_id, 1);
        assert_eq!(slice, b"X64NATIVE");

        // Non-0xFFFF target_arch must fail.
        let bad_arch = pack_test_auir(1, 1, b"X64NATIVE");
        assert_eq!(
            resolve_auir_section(&bad_arch, 1),
            Err(AbantoKernelError::InvalidArgument)
        );

        // Tampered payload byte must fail CRC-32 integrity check.
        let mut bad_crc = ok_buf;
        bad_crc[60] ^= 0xFF;
        assert_eq!(
            resolve_auir_section(&bad_crc, 1),
            Err(AbantoKernelError::PermissionDenied)
        );
    }
}
