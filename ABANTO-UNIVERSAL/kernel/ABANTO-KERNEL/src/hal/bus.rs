// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 HAL — Universal Bus & Device Matching)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral device discovery and driver matching contract.
//!
//! Unifies PCI/PCIe (`x86_64`/servers), Flattened Device Tree (`AArch64`/`RISC-V 64`
//! SoCs), ACPI (`x86_64`/`AArch64`), and virtual paravirt platforms (`virtio`)
//! inside one single matcher without hardware-specific forks.

use abanto_driver_api::{AbantoBusMatchKind, AbantoDriverManifest, AbantoPlatformBusMatch};
use abanto_kernel_abi::AbantoArchId;

/// Returns the architecture bit flag used in `AbantoDriverManifest::arch_mask`.
#[inline]
pub const fn arch_mask_bit(arch_id: AbantoArchId) -> u8 {
    match arch_id {
        AbantoArchId::X86_64 => 1 << 0,
        AbantoArchId::AArch64 => 1 << 1,
        AbantoArchId::RiscV64 => 1 << 2,
    }
}

/// Validates whether a driver manifest is compatible with the executing architecture.
#[inline]
pub const fn manifest_supports_arch(manifest: &AbantoDriverManifest, arch_id: AbantoArchId) -> bool {
    (manifest.arch_mask & arch_mask_bit(arch_id)) != 0
}

/// Computes a stable 64-bit FNV-1a hash for Device Tree `compatible` or ACPI `_HID` strings.
pub const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0usize;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Matches a discovered hardware bus record against a driver's declared bus rule.
pub const fn bus_record_matches(
    discovered: &AbantoPlatformBusMatch,
    driver_rule: &AbantoPlatformBusMatch,
) -> bool {
    if discovered.match_kind != driver_rule.match_kind {
        return false;
    }
    match discovered.match_kind {
        k if k == (AbantoBusMatchKind::GenericPlatform as u16) => {
            discovered.vendor_id == driver_rule.vendor_id
                && discovered.device_id == driver_rule.device_id
        }
        k if k == (AbantoBusMatchKind::PciDevice as u16) => {
            discovered.vendor_id == driver_rule.vendor_id
                && discovered.device_id == driver_rule.device_id
        }
        k if k == (AbantoBusMatchKind::DeviceTreeHash as u16)
            || k == (AbantoBusMatchKind::AcpiHidHash as u16) =>
        {
            discovered.compat_hash_lo != 0
                && discovered.compat_hash_lo == driver_rule.compat_hash_lo
                && discovered.compat_hash_hi == driver_rule.compat_hash_hi
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_pci_and_devicetree_records_across_arches() {
        let virtio_pci = AbantoPlatformBusMatch {
            match_kind: AbantoBusMatchKind::PciDevice as u16,
            flags: 0,
            vendor_id: 0x1AF4,
            device_id: 0x1042,
            reserved: 0,
            compat_hash_lo: 0,
            compat_hash_hi: 0,
        };
        assert!(bus_record_matches(&virtio_pci, &virtio_pci));

        let dt_hash = fnv1a_64(b"virtio,mmio");
        let dt_node = AbantoPlatformBusMatch {
            match_kind: AbantoBusMatchKind::DeviceTreeHash as u16,
            flags: 0,
            vendor_id: 0,
            device_id: 0,
            reserved: 0,
            compat_hash_lo: dt_hash,
            compat_hash_hi: 0,
        };
        assert!(bus_record_matches(&dt_node, &dt_node));
        assert!(!bus_record_matches(&dt_node, &virtio_pci));
    }
}
