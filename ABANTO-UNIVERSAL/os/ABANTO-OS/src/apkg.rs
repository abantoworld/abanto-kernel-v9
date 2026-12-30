// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-os (Independent Core 02 — `abanto-os.aos`)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **APKG** package header validator enforcing architecture compatibility
//! and headless/GUI mode flags before installation.

use abanto_os_api::{AbantoPkgHeader, ABANTO_PKG_HEADER_MAGIC};

/// Package flag indicating headless / CLI compatibility.
pub const APKG_FLAG_HEADLESS_OK: u32 = 1 << 0;
/// Package flag indicating the package requires `ASUTRA-GUI`.
pub const APKG_FLAG_REQUIRES_GUI: u32 = 1 << 1;

/// Validation failures returned by the APKG verifier.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApkgError {
    /// Header signature did not match `ABANTO_PKG_HEADER_MAGIC` ("APKG").
    InvalidMagic = 1,
    /// Package format version is unsupported.
    UnsupportedFormat = 2,
    /// Package does not target the active CPU architecture bit.
    ArchMismatch = 3,
    /// Payload, dependency, or signature offsets exceeded archive length.
    CorruptBounds = 4,
    /// Package requires GUI on a headless-only deployment.
    GuiUnavailable = 5,
}

/// Validates an [`AbantoPkgHeader`] against total archive size, target arch mask,
/// and whether `ASUTRA-GUI` is available in the current session.
pub const fn validate_package(
    hdr: &AbantoPkgHeader,
    total_archive_bytes: u64,
    target_arch_bit: u16,
    gui_available: bool,
) -> Result<(), ApkgError> {
    if hdr.magic != ABANTO_PKG_HEADER_MAGIC {
        return Err(ApkgError::InvalidMagic);
    }
    if hdr.format_version != 1 {
        return Err(ApkgError::UnsupportedFormat);
    }
    if (hdr.arch_mask & target_arch_bit) == 0 {
        return Err(ApkgError::ArchMismatch);
    }
    if hdr.payload_bytes == 0 || hdr.signature_bytes == 0 {
        return Err(ApkgError::CorruptBounds);
    }
    let sig_end = match hdr.signature_offset.checked_add(hdr.signature_bytes as u64) {
        Some(v) => v,
        None => return Err(ApkgError::CorruptBounds),
    };
    if hdr.deps_offset > total_archive_bytes || sig_end > total_archive_bytes {
        return Err(ApkgError::CorruptBounds);
    }
    if (hdr.flags & APKG_FLAG_REQUIRES_GUI) != 0 && !gui_available {
        return Err(ApkgError::GuiUnavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_arch_bounds_and_headless_policy() {
        let pkg = AbantoPkgHeader {
            magic: ABANTO_PKG_HEADER_MAGIC,
            format_version: 1,
            arch_mask: 0b111, // x86_64 | AArch64 | RISC-V 64
            payload_bytes: 1024,
            deps_offset: 40,
            signature_offset: 1064,
            signature_bytes: 64,
            flags: APKG_FLAG_REQUIRES_GUI,
        };
        assert_eq!(validate_package(&pkg, 2048, 0b010, true), Ok(()));
        assert_eq!(
            validate_package(&pkg, 2048, 0b010, false),
            Err(ApkgError::GuiUnavailable)
        );
    }
}
