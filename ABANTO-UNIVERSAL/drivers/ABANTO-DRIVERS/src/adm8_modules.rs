// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`*.adm` · ADM8 · Ring-3 Isolated Driver Framework)
// Environment: #![no_std], zero unsafe, zero alloc

//! Canonical Ring-3 isolated `ADM8` (`.adm`) hardware driver class descriptors
//! for NVMe, USB, GPU, Network, Audio, and Input.
//!
//! Strict Micro/Hybrid Kernel Boundary:
//! - None of these drivers execute inside `abanto-kernel.akb` (Ring-0).
//! - Every module declares `AbantoDriverIsolation::IsolatedDomain`, runs in its
//!   own hardware-isolated `CR3`/`TTBR0`/`satp` address space, and interacts
//!   with hardware exclusively via capability-checked MMIO, IRQ, and DMA grants.

use abanto_driver_api::{
    AbantoDriverCategory, AbantoDriverIsolation, AbantoDriverManifest, ABANTO_DRIVER_API_MAJOR,
    ABANTO_DRIVER_API_MINOR,
};
use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoCapRights, AbantoEnvelope8, ABANTO_KERNEL_ABI_MINOR, ENV8_ARCH_ALL,
    ENV8_FLAG_HEADLESS_OK, ENV8_FLAG_ISOLATED_PIE,
};

use crate::registry::{DriverRegistry, DriverRegistryError, ABANTO_DRIVER_MAGIC};

/// Complete metadata pairing a 32-byte `ADM8` artifact envelope with its
/// 32-byte [`AbantoDriverManifest`] for one isolated Ring-3 hardware driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adm8DriverModuleSpec {
    /// Canonical artifact file name (e.g., `"abanto-nvme.adm"`).
    pub artifact_name: &'static str,
    /// 32-byte `ADM8` canonical artifact envelope.
    pub envelope: AbantoEnvelope8,
    /// 32-byte driver manifest enforcing `IsolatedDomain` Ring-3 confinement.
    pub manifest: AbantoDriverManifest,
}

const fn make_adm8_spec(
    artifact_name: &'static str,
    category: AbantoDriverCategory,
    vendor_id: u32,
    device_id: u32,
    required_caps: u64,
    payload_bytes: u64,
) -> Adm8DriverModuleSpec {
    Adm8DriverModuleSpec {
        artifact_name,
        envelope: AbantoEnvelope8::new(
            AbantoArtifact8Kind::DriverAdm8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE,
            ABANTO_KERNEL_ABI_MINOR,
            payload_bytes,
            (32u64 + payload_bytes) as u32,
            64,
        ),
        manifest: AbantoDriverManifest {
            magic: ABANTO_DRIVER_MAGIC,
            api_major: ABANTO_DRIVER_API_MAJOR,
            api_minor: ABANTO_DRIVER_API_MINOR,
            category: category as u16,
            isolation: AbantoDriverIsolation::IsolatedDomain as u8,
            arch_mask: ENV8_ARCH_ALL as u8,
            vendor_id,
            device_id,
            required_caps,
        },
    }
}

/// Capability mask required by DMA/MMIO/IRQ-backed Ring-3 hardware drivers.
const CAP_DMA_MMIO_IRQ: u64 = AbantoCapRights::READ.0
    | AbantoCapRights::WRITE.0
    | AbantoCapRights::MMIO_MAP.0
    | AbantoCapRights::DMA_MAP.0
    | AbantoCapRights::IRQ_BIND.0;

/// Isolated Ring-3 NVMe storage controller driver (`abanto-nvme.adm`).
pub const ADM8_NVME: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-nvme.adm",
    AbantoDriverCategory::Nvme,
    0x0000_0000,
    0x0001_0001,
    CAP_DMA_MMIO_IRQ,
    16_384,
);

/// Isolated Ring-3 USB host controller & class driver (`abanto-usb.adm`).
pub const ADM8_USB: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-usb.adm",
    AbantoDriverCategory::Usb,
    0x0000_0000,
    0x0001_0002,
    CAP_DMA_MMIO_IRQ,
    16_384,
);

/// Isolated Ring-3 GPU acceleration & command-ring driver (`abanto-gpu.adm`).
pub const ADM8_GPU: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-gpu.adm",
    AbantoDriverCategory::Gpu,
    0x0000_0000,
    0x0001_0003,
    CAP_DMA_MMIO_IRQ | AbantoCapRights::DISPLAY_OWN.0,
    32_768,
);

/// Isolated Ring-3 network MAC/PHY driver (`abanto-net.adm`).
pub const ADM8_NETWORK: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-net.adm",
    AbantoDriverCategory::Ethernet,
    0x0000_0000,
    0x0001_0004,
    CAP_DMA_MMIO_IRQ,
    16_384,
);

/// Isolated Ring-3 audio DSP & stream driver (`abanto-audio.adm`).
pub const ADM8_AUDIO: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-audio.adm",
    AbantoDriverCategory::Audio,
    0x0000_0000,
    0x0001_0005,
    CAP_DMA_MMIO_IRQ,
    12_288,
);

/// Isolated Ring-3 HID keyboard/pointer/touch input driver (`abanto-input.adm`).
pub const ADM8_INPUT: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-input.adm",
    AbantoDriverCategory::Keyboard,
    0x0000_0000,
    0x0001_0006,
    AbantoCapRights::READ.0
        | AbantoCapRights::MMIO_MAP.0
        | AbantoCapRights::IRQ_BIND.0
        | AbantoCapRights::INPUT_OWN.0,
    8_192,
);

/// Isolated Ring-3 ACPI / platform power & thermal management driver (`power` in `abanto-drivers.adm`).
pub const ADM8_POWER: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-drivers.adm#power",
    AbantoDriverCategory::PowerManagement,
    0x0000_0000,
    0x0001_0007,
    AbantoCapRights::READ.0 | AbantoCapRights::MMIO_MAP.0 | AbantoCapRights::IRQ_BIND.0,
    8_192,
);

/// Isolated Ring-3 AFS-ULTIMA filesystem driver (`afs_ultima` in `abanto-drivers.adm`).
pub const ADM8_AFS_ULTIMA: Adm8DriverModuleSpec = make_adm8_spec(
    "abanto-drivers.adm#afs_ultima",
    AbantoDriverCategory::Storage,
    0x0000_0000,
    0x0001_0008,
    CAP_DMA_MMIO_IRQ,
    32_768,
);

/// Canonical single universal driver bundle filename packed on disk (`AUIR 0xFFFF`).
pub const UNIFIED_ADM8_BUNDLE_NAME: &str = "abanto-drivers.adm";

/// Six canonical hardware driver classes (kept for core hardware supervisor checks).
pub const CORE_ADM8_MODULES: [Adm8DriverModuleSpec; 6] = [
    ADM8_NVME,
    ADM8_USB,
    ADM8_GPU,
    ADM8_NETWORK,
    ADM8_AUDIO,
    ADM8_INPUT,
];

/// All eight isolated Ring-3 device classes packaged inside the single universal
/// `abanto-drivers.adm` (`AUIR 0xFFFF`) bundle:
/// NVMe/VirtIO-blk, USB xHCI/HID, GPU/GOP/VirtIO-GPU, Network/e1000e/VirtIO-Net/Wi-Fi,
/// Audio/HDA, Input, ACPI/Power, and AFS-ULTIMA FS.
pub const UNIFIED_ADM8_MODULES: [Adm8DriverModuleSpec; 8] = [
    ADM8_NVME,
    ADM8_USB,
    ADM8_GPU,
    ADM8_NETWORK,
    ADM8_AUDIO,
    ADM8_INPUT,
    ADM8_POWER,
    ADM8_AFS_ULTIMA,
];

/// Hardware auto-probe bitmask flags used to activate only matching classes from `abanto-drivers.adm`.
pub const ADM8_PROBE_NVME: u16 = 1 << 0;
pub const ADM8_PROBE_USB: u16 = 1 << 1;
pub const ADM8_PROBE_GPU: u16 = 1 << 2;
pub const ADM8_PROBE_NETWORK: u16 = 1 << 3;
pub const ADM8_PROBE_AUDIO: u16 = 1 << 4;
pub const ADM8_PROBE_INPUT: u16 = 1 << 5;
pub const ADM8_PROBE_POWER: u16 = 1 << 6;
pub const ADM8_PROBE_AFS_ULTIMA: u16 = 1 << 7;

/// Registers all six core hardware driver descriptors into `registry`
/// starting at endpoint ID `base_endpoint_id` (must be non-zero).
pub fn register_core_adm8_modules(
    registry: &mut DriverRegistry,
    base_endpoint_id: u64,
) -> Result<usize, DriverRegistryError> {
    if base_endpoint_id == 0 {
        return Err(DriverRegistryError::InvalidEndpoint);
    }
    let mut i = 0usize;
    while i < CORE_ADM8_MODULES.len() {
        let ep = abanto_ipc_protocol::AbantoEndpointId(base_endpoint_id.saturating_add(i as u64));
        let _slot = registry.register(CORE_ADM8_MODULES[i].manifest, ep)?;
        i += 1;
    }
    Ok(CORE_ADM8_MODULES.len())
}

/// Auto-activates ONLY the Ring-3 isolated driver domains from the single universal
/// `abanto-drivers.adm` bundle whose hardware class matched PCIe/ACPI/DTB/USB probing.
pub fn activate_probed_drivers(
    registry: &mut DriverRegistry,
    probed_mask: u16,
    base_endpoint_id: u64,
) -> Result<usize, DriverRegistryError> {
    if base_endpoint_id == 0 {
        return Err(DriverRegistryError::InvalidEndpoint);
    }
    let mut activated = 0usize;
    let mut i = 0usize;
    while i < UNIFIED_ADM8_MODULES.len() {
        if (probed_mask & (1u16 << i)) != 0 {
            let ep = abanto_ipc_protocol::AbantoEndpointId(base_endpoint_id.saturating_add(i as u64));
            let _slot = registry.register(UNIFIED_ADM8_MODULES[i].manifest, ep)?;
            activated += 1;
        }
        i += 1;
    }
    Ok(activated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_hardware_drivers_are_isolated_ring3_adm8_modules() {
        let mut reg = DriverRegistry::new();
        assert_eq!(register_core_adm8_modules(&mut reg, 100), Ok(6));

        for spec in CORE_ADM8_MODULES {
            let total = 32 + spec.envelope.payload_bytes + 64;
            assert_eq!(spec.envelope.validate(total), Ok(AbantoArtifact8Kind::DriverAdm8));
            assert_eq!(spec.manifest.isolation, AbantoDriverIsolation::IsolatedDomain as u8);
            assert!(spec.artifact_name.ends_with(".adm"));
        }
    }

    #[test]
    fn unified_abanto_drivers_bundle_auto_activates_only_probed_hardware() {
        let mut reg = DriverRegistry::new();
        let mask = ADM8_PROBE_NVME | ADM8_PROBE_GPU | ADM8_PROBE_USB | ADM8_PROBE_AFS_ULTIMA;
        assert_eq!(activate_probed_drivers(&mut reg, mask, 200), Ok(4));
        assert_eq!(UNIFIED_ADM8_BUNDLE_NAME, "abanto-drivers.adm");
        for spec in UNIFIED_ADM8_MODULES {
            let total = 32 + spec.envelope.payload_bytes + 64;
            assert_eq!(spec.envelope.validate(total), Ok(AbantoArtifact8Kind::DriverAdm8));
            assert_eq!(spec.manifest.isolation, AbantoDriverIsolation::IsolatedDomain as u8);
        }
    }
}
