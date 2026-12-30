// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original **`abanto_bin`** loader validating 32-byte `AKB8`/`AOS8`/`AUI8`/`ADM8`/`AEP8`
//! images and enforcing Ring-0 / Ring-3 privilege tiers prior to domain creation.

use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoEnvelope8, AbantoArchId, AbantoKernelError, ENVELOPE8_SIZE_BYTES,
};

use crate::hal::bus::arch_mask_bit;

/// Execution tier assignment for verified ABANTO binaries (`AKB8` runs Tier 0/1/2/4).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionTier {
    /// Ring-0 privileged kernel (`abanto-kernel.akb` / `AKB8`).
    Ring0Kernel = 0,
    /// Isolated Ring-3 operating system core (`abanto-os.aos` / `AOS8`).
    Ring3Os = 1,
    /// Isolated Ring-3 spatial graphical engine (`asutra-gui.aui` / `AUI8`).
    Ring3Gui = 2,
    /// Isolated Ring-3 hardware driver domain (`ADM8`).
    Ring3Driver = 3,
    /// Isolated Ring-3 execution package / app / CLI (`AEP8`).
    Ring3App = 4,
}

/// Verified image plan returned by [`load_abanto_bin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadedAbantoBin {
    /// Validated canonical 32-byte header.
    pub envelope: AbantoEnvelope8,
    /// Artifact classification (`AKB8`/`AOS8`/`AUI8`/`ADM8`/`AEP8`).
    pub kind: AbantoArtifact8Kind,
    /// Assigned execution tier.
    pub tier: ExecutionTier,
    /// Byte offset where executable payload begins (`32`).
    pub payload_offset: usize,
    /// Executable payload byte length.
    pub payload_bytes: u64,
    /// True when the loader must allocate a distinct isolated CR3/TTBR0/satp root.
    pub requires_cr3_isolation: bool,
}

/// Maps a validated 32-byte artifact kind onto its mandatory execution tier.
pub const fn tier_for_kind(kind: AbantoArtifact8Kind) -> ExecutionTier {
    match kind {
        AbantoArtifact8Kind::KernelAkb8 => ExecutionTier::Ring0Kernel,
        AbantoArtifact8Kind::OsAos8 => ExecutionTier::Ring3Os,
        AbantoArtifact8Kind::GuiAui8 => ExecutionTier::Ring3Gui,
        AbantoArtifact8Kind::DriverAdm8 => ExecutionTier::Ring3Driver,
        AbantoArtifact8Kind::PackageAep8 => ExecutionTier::Ring3App,
    }
}

/// Validates a raw 32-byte `abanto_bin` image slice for execution on `active_arch`.
pub fn load_abanto_bin(
    image: &[u8],
    active_arch: AbantoArchId,
) -> Result<LoadedAbantoBin, AbantoKernelError> {
    if image.len() < ENVELOPE8_SIZE_BYTES {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let mut header_bytes = [0u8; ENVELOPE8_SIZE_BYTES];
    header_bytes.copy_from_slice(&image[..ENVELOPE8_SIZE_BYTES]);
    let envelope = AbantoEnvelope8::from_le_bytes(header_bytes);
    let kind = envelope.validate(image.len() as u64)?;

    let arch_bit = arch_mask_bit(active_arch) as u16;
    if (envelope.arch_mask & arch_bit) == 0 {
        return Err(AbantoKernelError::UnsupportedArch);
    }

    let tier = tier_for_kind(kind);
    Ok(LoadedAbantoBin {
        envelope,
        kind,
        tier,
        payload_offset: ENVELOPE8_SIZE_BYTES,
        payload_bytes: envelope.payload_bytes,
        requires_cr3_isolation: kind.is_ring3_isolated(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{ENV8_ARCH_ALL, ENV8_FLAG_ISOLATED_PIE};

    #[test]
    fn validates_adm8_and_aep8_with_mandatory_cr3_isolation() {
        let mut buf = [0u8; 32 + 128 + 64];
        let env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::DriverAdm8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_ISOLATED_PIE,
            1,
            128,
            32 + 128,
            64,
        );
        buf[..32].copy_from_slice(&env.to_le_bytes());
        let loaded = load_abanto_bin(&buf, AbantoArchId::X86_64).expect("adm8 loaded");
        assert_eq!(loaded.tier, ExecutionTier::Ring3Driver);
        assert!(loaded.requires_cr3_isolation);

        let aep = AbantoEnvelope8::new(
            AbantoArtifact8Kind::PackageAep8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_ISOLATED_PIE,
            1,
            128,
            32 + 128,
            64,
        );
        buf[..32].copy_from_slice(&aep.to_le_bytes());
        let loaded_aep = load_abanto_bin(&buf, AbantoArchId::RiscV64).expect("aep8 loaded");
        assert_eq!(loaded_aep.tier, ExecutionTier::Ring3App);
        assert!(loaded_aep.requires_cr3_isolation);
    }
}
