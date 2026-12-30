// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-heap NVMe GPT scanner locating the original **`ABANTO-AFS24`** partition.
//!
//! Operates directly over borrowed raw sector/byte slices read from an NVMe
//! block controller (no heap, no foreign partition-table libraries, zero `unsafe`).

/// Standard GPT header magic ("EFI PART").
pub const GPT_HEADER_MAGIC: [u8; 8] = *b"EFI PART";

/// UTF-16LE label prefix identifying an original `ABANTO-AFS24` root partition.
pub const ABANTO_AFS24_LABEL: &[u8; 12] = b"ABANTO-AFS24";

/// Discovered `ABANTO-AFS24` partition extent on an NVMe namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Afs24Partition {
    /// Zero-based GPT entry index.
    pub entry_index: u32,
    /// First logical block address (inclusive).
    pub first_lba: u64,
    /// Last logical block address (inclusive).
    pub last_lba: u64,
    /// Total partition size in 512-byte LBAs.
    pub sector_count: u64,
    /// Partition type GUID bytes (16 bytes, little-endian GPT wire order).
    pub type_guid: [u8; 16],
}

/// Errors returned by the NVMe GPT `ABANTO-AFS24` scanner.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Afs24ScanError {
    /// Provided GPT header buffer was shorter than 92 bytes.
    BufferTooShort = 1,
    /// GPT header signature did not equal `"EFI PART"`.
    InvalidGptSignature = 2,
    /// Entry size was smaller than 128 bytes or invalid.
    InvalidEntrySize = 3,
    /// No GPT partition entry carried the `ABANTO-AFS24` UTF-16LE label.
    PartitionNotFound = 4,
    /// Partition LBA bounds were inverted (`last_lba < first_lba`).
    InvalidLbaBounds = 5,
}

/// Validates a GPT header sector (minimum 92 bytes) and returns `(num_entries, entry_size)`.
pub fn parse_gpt_header(header_sector: &[u8]) -> Result<(u32, u32), Afs24ScanError> {
    if header_sector.len() < 92 {
        return Err(Afs24ScanError::BufferTooShort);
    }
    if &header_sector[0..8] != &GPT_HEADER_MAGIC {
        return Err(Afs24ScanError::InvalidGptSignature);
    }
    let num_entries = u32::from_le_bytes([
        header_sector[80],
        header_sector[81],
        header_sector[82],
        header_sector[83],
    ]);
    let entry_size = u32::from_le_bytes([
        header_sector[84],
        header_sector[85],
        header_sector[86],
        header_sector[87],
    ]);
    if entry_size < 128 || num_entries == 0 {
        return Err(Afs24ScanError::InvalidEntrySize);
    }
    Ok((num_entries, entry_size))
}

/// Checks whether a 72-byte UTF-16LE GPT partition name begins with `"ABANTO-AFS24"`.
pub fn matches_afs24_label(utf16le_name: &[u8]) -> bool {
    let required_bytes = ABANTO_AFS24_LABEL.len() * 2;
    if utf16le_name.len() < required_bytes {
        return false;
    }
    let mut i = 0usize;
    while i < ABANTO_AFS24_LABEL.len() {
        let lo = utf16le_name[i * 2];
        let hi = utf16le_name[i * 2 + 1];
        if hi != 0 || lo != ABANTO_AFS24_LABEL[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Scans a raw GPT partition entry array for the first valid `ABANTO-AFS24` volume.
pub fn scan_gpt_for_afs24(
    header_sector: &[u8],
    entries_buf: &[u8],
) -> Result<Afs24Partition, Afs24ScanError> {
    let (num_entries, entry_size) = parse_gpt_header(header_sector)?;
    let stride = entry_size as usize;

    let mut idx = 0u32;
    while idx < num_entries {
        let offset = (idx as usize).saturating_mul(stride);
        let Some(end) = offset.checked_add(stride) else {
            break;
        };
        if end > entries_buf.len() {
            break;
        }
        let entry = &entries_buf[offset..end];
        let mut type_guid = [0u8; 16];
        type_guid.copy_from_slice(&entry[0..16]);

        // Skip empty GPT slots (all-zero type GUID).
        let is_empty = type_guid.iter().all(|b| *b == 0);
        if !is_empty && matches_afs24_label(&entry[56..128]) {
            let first_lba = u64::from_le_bytes([
                entry[32], entry[33], entry[34], entry[35], entry[36], entry[37], entry[38],
                entry[39],
            ]);
            let last_lba = u64::from_le_bytes([
                entry[40], entry[41], entry[42], entry[43], entry[44], entry[45], entry[46],
                entry[47],
            ]);
            if last_lba < first_lba {
                return Err(Afs24ScanError::InvalidLbaBounds);
            }
            let sector_count = last_lba - first_lba + 1;
            return Ok(Afs24Partition {
                entry_index: idx,
                first_lba,
                last_lba,
                sector_count,
                type_guid,
            });
        }
        idx += 1;
    }

    Err(Afs24ScanError::PartitionNotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_abanto_afs24_partition_in_nvme_gpt_buffer() {
        let mut hdr = [0u8; 92];
        hdr[0..8].copy_from_slice(&GPT_HEADER_MAGIC);
        hdr[80..84].copy_from_slice(&2u32.to_le_bytes());
        hdr[84..88].copy_from_slice(&128u32.to_le_bytes());

        let mut entries = [0u8; 256];
        // Entry 1: valid ABANTO-AFS24 volume at LBA 2048..=4095
        let e1 = &mut entries[128..256];
        e1[0] = 0xAA;
        e1[32..40].copy_from_slice(&2048u64.to_le_bytes());
        e1[40..48].copy_from_slice(&4095u64.to_le_bytes());
        for (i, ch) in ABANTO_AFS24_LABEL.iter().enumerate() {
            e1[56 + i * 2] = *ch;
            e1[56 + i * 2 + 1] = 0;
        }

        let part = scan_gpt_for_afs24(&hdr, &entries).expect("found AFS24");
        assert_eq!(part.entry_index, 1);
        assert_eq!(part.first_lba, 2048);
        assert_eq!(part.sector_count, 2048);
    }
}
