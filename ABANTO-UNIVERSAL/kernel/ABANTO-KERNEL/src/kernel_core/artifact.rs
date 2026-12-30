// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Canonical Three-Artifact Loader Policy — Zero Heap, Zero unsafe)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-heap validation rules for canonical ABANTO V9 artifacts:
//! `abanto-kernel.akb` (Ring-0), `abanto-os.aos` (Ring-3), and `asutra-gui.aui` (Ring-3).

use abanto_kernel_abi::{
    AbantoArchId, AbantoArtifactHeader, AbantoArtifactKind, AbantoBootMode, ABANTO_ARTIFACT_FLAG_DIRECT_KERNEL,
    ABANTO_ARTIFACT_FLAG_HEADLESS_OK, ABANTO_ARTIFACT_FLAG_OS_ADAPTER, ABANTO_ARTIFACT_FLAG_PIE,
};

/// Hardware execution privilege level bound to a validated artifact.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivilegeDomain {
    /// Privileged hardware kernel (`x86_64` CPL 0, `AArch64` EL1, `RISC-V` S-Mode).
    Ring0Kernel = 0,
    /// Unprivileged isolated user domain (`x86_64` CPL 3, `AArch64` EL0, `RISC-V` U-Mode).
    Ring3Isolated = 3,
}

/// Errors emitted while validating canonical V9 artifact headers against boot & arch rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtifactValidationError {
    /// Envelope magic, version, or byte offsets failed structural verification.
    InvalidEnvelope,
    /// Artifact target architecture did not match the running Ring-0 kernel.
    ArchitectureMismatch,
    /// Artifact security epoch regressed below the platform minimum watermark.
    RollbackRejected,
    /// Artifact flags or kind do not support the active [`AbantoBootMode`].
    IncompatibleBootMode,
    /// Ring-3 artifact failed required position-independent (`PIE`) execution invariant.
    Ring3PieRequired,
}

/// Returns the mandatory hardware privilege level for each canonical artifact kind.
#[inline]
pub const fn privilege_domain_for(kind: AbantoArtifactKind) -> PrivilegeDomain {
    match kind {
        AbantoArtifactKind::KernelAkb => PrivilegeDomain::Ring0Kernel,
        AbantoArtifactKind::OsAos | AbantoArtifactKind::GuiAui => PrivilegeDomain::Ring3Isolated,
    }
}

/// Parses raw `AbantoArtifactHeader::artifact_kind` without unsafe transmutes.
#[inline]
pub const fn parse_artifact_kind(raw: u16) -> Result<AbantoArtifactKind, ArtifactValidationError> {
    match raw {
        1 => Ok(AbantoArtifactKind::KernelAkb),
        2 => Ok(AbantoArtifactKind::OsAos),
        3 => Ok(AbantoArtifactKind::GuiAui),
        _ => Err(ArtifactValidationError::InvalidEnvelope),
    }
}

/// Validates a canonical `.akb`, `.aos`, or `.aui` envelope against host arch,
/// anti-rollback epoch, Ring-3 PIE mandate, and active boot personality with zero heap.
pub const fn validate_canonical_artifact(
    header: &AbantoArtifactHeader,
    total_image_bytes: u64,
    running_arch: AbantoArchId,
    min_security_epoch: u64,
    boot_mode: AbantoBootMode,
) -> Result<PrivilegeDomain, ArtifactValidationError> {
    if matches!(header.validate(total_image_bytes), Err(_)) {
        return Err(ArtifactValidationError::InvalidEnvelope);
    }
    if header.arch_id != (running_arch as u16) {
        return Err(ArtifactValidationError::ArchitectureMismatch);
    }
    if header.security_epoch < min_security_epoch {
        return Err(ArtifactValidationError::RollbackRejected);
    }
    let kind = match parse_artifact_kind(header.artifact_kind) {
        Ok(k) => k,
        Err(e) => return Err(e),
    };
    let domain = privilege_domain_for(kind);
    match kind {
        AbantoArtifactKind::KernelAkb => {}
        AbantoArtifactKind::OsAos => {
            if (header.flags & ABANTO_ARTIFACT_FLAG_PIE) == 0 {
                return Err(ArtifactValidationError::Ring3PieRequired);
            }
            if matches!(boot_mode, AbantoBootMode::MinimalKernel | AbantoBootMode::DirectGuiMode) {
                return Err(ArtifactValidationError::IncompatibleBootMode);
            }
            if matches!(boot_mode, AbantoBootMode::CliMode | AbantoBootMode::HeadlessMode)
                && (header.flags & ABANTO_ARTIFACT_FLAG_HEADLESS_OK) == 0
            {
                return Err(ArtifactValidationError::IncompatibleBootMode);
            }
        }
        AbantoArtifactKind::GuiAui => {
            if (header.flags & ABANTO_ARTIFACT_FLAG_PIE) == 0 {
                return Err(ArtifactValidationError::Ring3PieRequired);
            }
            match boot_mode {
                AbantoBootMode::GuiMode => {
                    if (header.flags & ABANTO_ARTIFACT_FLAG_OS_ADAPTER) == 0 {
                        return Err(ArtifactValidationError::IncompatibleBootMode);
                    }
                }
                AbantoBootMode::DirectGuiMode => {
                    if (header.flags & ABANTO_ARTIFACT_FLAG_DIRECT_KERNEL) == 0 {
                        return Err(ArtifactValidationError::IncompatibleBootMode);
                    }
                }
                AbantoBootMode::MinimalKernel
                | AbantoBootMode::CliMode
                | AbantoBootMode::HeadlessMode
                | AbantoBootMode::RecoveryMode => {
                    return Err(ArtifactValidationError::IncompatibleBootMode);
                }
            }
        }
    }
    Ok(domain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{
        ABANTO_ARTIFACT_HEADER_VERSION, ABANTO_ARTIFACT_MAGIC_AOS, ABANTO_ARTIFACT_MAGIC_AUI,
        ABANTO_KERNEL_ABI_MAJOR, ABANTO_KERNEL_ABI_MINOR,
    };

    #[test]
    fn validates_direct_gui_and_headless_os_mode_boundaries() {
        let aos_hdr = AbantoArtifactHeader {
            magic: ABANTO_ARTIFACT_MAGIC_AOS,
            header_version: ABANTO_ARTIFACT_HEADER_VERSION,
            arch_id: AbantoArchId::X86_64 as u16,
            artifact_kind: AbantoArtifactKind::OsAos as u16,
            flags: ABANTO_ARTIFACT_FLAG_PIE | ABANTO_ARTIFACT_FLAG_HEADLESS_OK,
            abi_major: ABANTO_KERNEL_ABI_MAJOR,
            abi_minor: ABANTO_KERNEL_ABI_MINOR,
            security_epoch: 5,
            entry_vaddr: 0x1000,
            payload_offset: 64,
            payload_bytes: 4096,
            section_table_offset: 4096,
            sig_offset: 4160,
            sig_bytes: 64,
        };
        assert_eq!(
            validate_canonical_artifact(&aos_hdr, 4224, AbantoArchId::X86_64, 5, AbantoBootMode::HeadlessMode),
            Ok(PrivilegeDomain::Ring3Isolated)
        );
        // abanto-os.aos is rejected in Mode 4 (DirectGuiMode).
        assert_eq!(
            validate_canonical_artifact(&aos_hdr, 4224, AbantoArchId::X86_64, 5, AbantoBootMode::DirectGuiMode),
            Err(ArtifactValidationError::IncompatibleBootMode)
        );

        let aui_hdr = AbantoArtifactHeader {
            magic: ABANTO_ARTIFACT_MAGIC_AUI,
            header_version: ABANTO_ARTIFACT_HEADER_VERSION,
            arch_id: AbantoArchId::RiscV64 as u16,
            artifact_kind: AbantoArtifactKind::GuiAui as u16,
            flags: ABANTO_ARTIFACT_FLAG_PIE | ABANTO_ARTIFACT_FLAG_DIRECT_KERNEL,
            abi_major: ABANTO_KERNEL_ABI_MAJOR,
            abi_minor: ABANTO_KERNEL_ABI_MINOR,
            security_epoch: 5,
            entry_vaddr: 0x1000,
            payload_offset: 64,
            payload_bytes: 4096,
            section_table_offset: 4096,
            sig_offset: 4160,
            sig_bytes: 64,
        };
        assert_eq!(
            validate_canonical_artifact(&aui_hdr, 4224, AbantoArchId::RiscV64, 5, AbantoBootMode::DirectGuiMode),
            Ok(PrivilegeDomain::Ring3Isolated)
        );
        // Anti-rollback check rejects older epoch.
        assert_eq!(
            validate_canonical_artifact(&aui_hdr, 4224, AbantoArchId::RiscV64, 6, AbantoBootMode::DirectGuiMode),
            Err(ArtifactValidationError::RollbackRejected)
        );
    }
}
