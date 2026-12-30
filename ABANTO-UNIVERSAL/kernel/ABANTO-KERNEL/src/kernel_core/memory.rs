// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral physical memory map validation and accounting.
//!
//! Operates exclusively on borrowed `&[AbantoMemoryRegion]` slices parameterized by
//! [`PageGranule`], eliminating hardcoded 4 KiB assumptions and heap allocation.

use abanto_kernel_abi::{AbantoMemoryKind, AbantoMemoryRegion};

use crate::hal::PageGranule;

/// Errors returned while validating a firmware-provided physical memory map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryMapError {
    /// Memory map slice contained zero entries.
    EmptyMap,
    /// A region reported `byte_len == 0`.
    ZeroLengthRegion,
    /// `phys_start + byte_len` overflowed `u64`.
    AddressOverflow,
    /// A `Usable` region failed alignment checks for the active [`PageGranule`].
    UnalignedUsableRegion,
    /// Two memory regions overlapped in physical address space.
    OverlappingRegions,
    /// A region carried an unrecognized [`AbantoMemoryKind`] discriminant.
    InvalidRegionKind,
}

/// Aggregated physical memory statistics computed from a validated boot map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MemoryMapSummary {
    /// Total valid region descriptor count.
    pub region_count: usize,
    /// Bytes classified as [`AbantoMemoryKind::Usable`].
    pub usable_bytes: u64,
    /// Bytes classified as [`AbantoMemoryKind::BootReclaimable`].
    pub reclaimable_bytes: u64,
    /// Bytes classified as [`AbantoMemoryKind::PlatformReserved`].
    pub reserved_bytes: u64,
    /// Bytes classified as [`AbantoMemoryKind::KernelImage`].
    pub kernel_image_bytes: u64,
    /// Bytes classified as [`AbantoMemoryKind::Framebuffer`].
    pub framebuffer_bytes: u64,
    /// Bytes classified as [`AbantoMemoryKind::Defective`].
    pub defective_bytes: u64,
    /// Highest exclusive physical address observed across all regions.
    pub max_phys_end: u64,
}

impl MemoryMapSummary {
    /// Returns total non-defective physical bytes accounted for across all kinds.
    #[inline]
    pub const fn total_bytes(&self) -> u64 {
        self.usable_bytes
            .saturating_add(self.reclaimable_bytes)
            .saturating_add(self.reserved_bytes)
            .saturating_add(self.kernel_image_bytes)
            .saturating_add(self.framebuffer_bytes)
            .saturating_add(self.defective_bytes)
    }
}

/// Parses a raw `AbantoMemoryRegion::kind` discriminant without unsafe transmutes.
#[inline]
pub const fn parse_memory_kind(raw: u32) -> Result<AbantoMemoryKind, MemoryMapError> {
    match raw {
        1 => Ok(AbantoMemoryKind::Usable),
        2 => Ok(AbantoMemoryKind::BootReclaimable),
        3 => Ok(AbantoMemoryKind::PlatformReserved),
        4 => Ok(AbantoMemoryKind::KernelImage),
        5 => Ok(AbantoMemoryKind::Framebuffer),
        6 => Ok(AbantoMemoryKind::Defective),
        _ => Err(MemoryMapError::InvalidRegionKind),
    }
}

/// Validates physical memory regions against overflow, alignment, kind, and
/// overlap invariants using zero dynamic allocation.
///
/// Adjacent intervals (`[a, b)` and `[b, c)`) are accepted. Strictly
/// overlapping ranges (`a_start < b_end && b_start < a_end`) are rejected.
pub fn validate_memory_regions(
    regions: &[AbantoMemoryRegion],
    granule: PageGranule,
) -> Result<MemoryMapSummary, MemoryMapError> {
    if regions.is_empty() {
        return Err(MemoryMapError::EmptyMap);
    }

    let mut summary = MemoryMapSummary {
        region_count: regions.len(),
        ..MemoryMapSummary::default()
    };

    let mut i = 0usize;
    while i < regions.len() {
        let r = regions[i];
        if r.byte_len == 0 {
            return Err(MemoryMapError::ZeroLengthRegion);
        }
        let end = r
            .phys_start
            .checked_add(r.byte_len)
            .ok_or(MemoryMapError::AddressOverflow)?;
        let kind = parse_memory_kind(r.kind)?;

        if matches!(kind, AbantoMemoryKind::Usable)
            && (!granule.is_aligned(r.phys_start) || !granule.is_aligned(r.byte_len))
        {
            return Err(MemoryMapError::UnalignedUsableRegion);
        }

        let mut j = i + 1;
        while j < regions.len() {
            let other = regions[j];
            let other_end = other
                .phys_start
                .checked_add(other.byte_len)
                .ok_or(MemoryMapError::AddressOverflow)?;
            if r.phys_start < other_end && other.phys_start < end {
                return Err(MemoryMapError::OverlappingRegions);
            }
            j += 1;
        }

        match kind {
            AbantoMemoryKind::Usable => {
                summary.usable_bytes = summary
                    .usable_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
            AbantoMemoryKind::BootReclaimable => {
                summary.reclaimable_bytes = summary
                    .reclaimable_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
            AbantoMemoryKind::PlatformReserved => {
                summary.reserved_bytes = summary
                    .reserved_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
            AbantoMemoryKind::KernelImage => {
                summary.kernel_image_bytes = summary
                    .kernel_image_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
            AbantoMemoryKind::Framebuffer => {
                summary.framebuffer_bytes = summary
                    .framebuffer_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
            AbantoMemoryKind::Defective => {
                summary.defective_bytes = summary
                    .defective_bytes
                    .checked_add(r.byte_len)
                    .ok_or(MemoryMapError::AddressOverflow)?;
            }
        }

        if end > summary.max_phys_end {
            summary.max_phys_end = end;
        }
        i += 1;
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(phys_start: u64, byte_len: u64, kind: AbantoMemoryKind) -> AbantoMemoryRegion {
        AbantoMemoryRegion {
            phys_start,
            byte_len,
            kind: kind as u32,
            flags: 0,
        }
    }

    #[test]
    fn accepts_adjacent_valid_regions_and_sums_correctly() {
        let map = [
            reg(0x0000_0000, 0x0010_0000, AbantoMemoryKind::PlatformReserved),
            reg(0x0010_0000, 0x0020_0000, AbantoMemoryKind::KernelImage),
            reg(0x0030_0000, 0x00D0_0000, AbantoMemoryKind::Usable),
            reg(0x0100_0000, 0x0004_0000, AbantoMemoryKind::BootReclaimable),
        ];
        let summary = validate_memory_regions(&map, PageGranule::K4).expect("valid map");
        assert_eq!(summary.region_count, 4);
        assert_eq!(summary.usable_bytes, 0x00D0_0000);
        assert_eq!(summary.kernel_image_bytes, 0x0020_0000);
        assert_eq!(summary.reserved_bytes, 0x0010_0000);
        assert_eq!(summary.reclaimable_bytes, 0x0004_0000);
        assert_eq!(summary.max_phys_end, 0x0104_0000);
    }

    #[test]
    fn rejects_overlap_overflow_zero_len_bad_kind_and_granule_mismatch() {
        assert_eq!(
            validate_memory_regions(&[], PageGranule::K4),
            Err(MemoryMapError::EmptyMap)
        );
        assert_eq!(
            validate_memory_regions(
                &[reg(0x1000, 0, AbantoMemoryKind::Usable)],
                PageGranule::K4
            ),
            Err(MemoryMapError::ZeroLengthRegion)
        );
        assert_eq!(
            validate_memory_regions(
                &[reg(u64::MAX - 0xFFF, 0x2000, AbantoMemoryKind::PlatformReserved)],
                PageGranule::K4
            ),
            Err(MemoryMapError::AddressOverflow)
        );
        assert_eq!(
            validate_memory_regions(
                &[
                    reg(0x1000, 0x4000, AbantoMemoryKind::Usable),
                    reg(0x3000, 0x4000, AbantoMemoryKind::KernelImage),
                ],
                PageGranule::K4
            ),
            Err(MemoryMapError::OverlappingRegions)
        );
        assert_eq!(
            validate_memory_regions(
                &[AbantoMemoryRegion {
                    phys_start: 0x1000,
                    byte_len: 0x1000,
                    kind: 99,
                    flags: 0,
                }],
                PageGranule::K4
            ),
            Err(MemoryMapError::InvalidRegionKind)
        );
        // 4 KiB-aligned usable region is rejected under 64 KiB granule, accepted under NoMmu.
        let r4k = [reg(0x1000, 0x1000, AbantoMemoryKind::Usable)];
        assert_eq!(
            validate_memory_regions(&r4k, PageGranule::K64),
            Err(MemoryMapError::UnalignedUsableRegion)
        );
        assert!(validate_memory_regions(&r4k, PageGranule::NoMmu).is_ok());
    }
}
