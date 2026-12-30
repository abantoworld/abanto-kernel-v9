// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Contract: abanto-driver-api v1.1.0
// Phase: Phase 1 / Canonical V9 Contract Hardening
// Status: CONTRACT AUTHORED (Driver runtime implementations scheduled for Phase 3 & Phase 8)

//! Original driver lifecycle, hardware isolation, and DMA descriptor contract
//! for `ABANTO-DRIVERS`.

#![no_std]

use core::mem::{align_of, size_of};

pub use abanto_ipc_protocol::AbantoEndpointId;
pub use abanto_kernel_abi::{AbantoArchId, AbantoCapToken};

/// Major version of the universal driver API contract.
pub const ABANTO_DRIVER_API_MAJOR: u16 = 1;

/// Minor version of the universal driver API contract.
pub const ABANTO_DRIVER_API_MINOR: u16 = 1;

/// Supported independent driver categories in ABANTO-DRIVERS.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoDriverCategory {
    /// Hardware graphics accelerator driver.
    Gpu = 1,
    /// Display controller and modesetting driver.
    Display = 2,
    /// Digital audio engine and codec driver.
    Audio = 3,
    /// Generic block storage controller driver.
    Storage = 4,
    /// NVMe solid-state storage driver.
    Nvme = 5,
    /// SATA / AHCI controller driver.
    Sata = 6,
    /// USB host controller and class driver.
    Usb = 7,
    /// PCIe bus enumerator and bridge driver.
    Pcie = 8,
    /// Wireless LAN radio driver.
    Wifi = 9,
    /// Wired Ethernet MAC/PHY driver.
    Ethernet = 10,
    /// Bluetooth HCI / controller driver.
    Bluetooth = 11,
    /// Keyboard HID driver.
    Keyboard = 12,
    /// Mouse / pointer HID driver.
    Mouse = 13,
    /// Multi-touch panel driver.
    Touchscreen = 14,
    /// Camera / imaging sensor driver.
    Camera = 15,
    /// Platform power, thermal, and battery driver.
    PowerManagement = 16,
}

/// Fault-isolation execution domain for a driver module.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoDriverIsolation {
    /// Preferred mode: isolated user-space protection domain communicating via IPC.
    IsolatedDomain = 0,
    /// Restricted early-boot HAL module required before user domains start.
    EarlyHalModule = 1,
}

/// Static declaration block embedded inside every loadable ABANTO driver module (v1.0 compat, 32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoDriverManifest {
    /// Magic identifier ("ABND").
    pub magic: u32,
    /// Expected `abanto-driver-api` major version.
    pub api_major: u16,
    /// Expected `abanto-driver-api` minor version.
    pub api_minor: u16,
    /// Driver category (`AbantoDriverCategory`).
    pub category: u16,
    /// Isolation domain (`AbantoDriverIsolation`).
    pub isolation: u8,
    /// Target architecture bitmask (bit 0 = x86_64, bit 1 = AArch64, bit 2 = RISC-V 64).
    pub arch_mask: u8,
    /// Vendor PCI/platform identifier (0 if virtual/generic).
    pub vendor_id: u32,
    /// Device identifier paired with `vendor_id`.
    pub device_id: u32,
    /// Required capability bitmask requested at driver load time.
    pub required_caps: u64,
}

/// Hardware bus binding mechanism supported beyond PCI vendor/device IDs (ARM/RISC-V SoCs).
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoBusMatchKind {
    /// Virtual or platform-generic software/paravirt device (`virtio`, framebuffer).
    GenericPlatform = 0,
    /// PCI / PCIe vendor + device + class triplet.
    PciDevice = 1,
    /// Flattened Device Tree (`compatible` FNV-1a / SHA hash + MMIO class).
    DeviceTreeHash = 2,
    /// ACPI HID / CID hash match.
    AcpiHidHash = 3,
}

/// Architecture-neutral bus matching record for multi-arch driver binding (32 bytes, zero padding).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoPlatformBusMatch {
    /// Match classification (`AbantoBusMatchKind`).
    pub match_kind: u16,
    /// Reserved alignment flags (must be zero in v1.1).
    pub flags: u16,
    /// Primary vendor or subsystem identifier.
    pub vendor_id: u32,
    /// Primary device or class identifier.
    pub device_id: u32,
    /// Reserved alignment field (must be zero in v1.1).
    pub reserved: u32,
    /// Stable 64-bit hash of FDT `compatible` or ACPI `_HID`/`_CID` string (0 if PCI/generic).
    pub compat_hash_lo: u64,
    /// Upper 64 bits of 128-bit bus match digest (0 if 64-bit / PCI).
    pub compat_hash_hi: u64,
}

/// Direction of a DMA buffer transfer verified through the HAL.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoDmaDirection {
    /// Host memory to hardware peripheral.
    ToDevice = 0,
    /// Hardware peripheral to host memory.
    FromDevice = 1,
    /// Bidirectional transfer ring.
    Bidirectional = 2,
}

/// Bounded DMA buffer descriptor exchanged with the HAL DMA subsystem.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoDmaBufferDesc {
    /// I/O virtual address programmed into the device (never an unchecked raw pointer).
    pub io_addr: u64,
    /// Length of the mapped DMA buffer in bytes.
    pub byte_len: u64,
    /// Capability token proving ownership of this device DMA window.
    pub window_cap: AbantoCapToken,
    /// Transfer direction (`AbantoDmaDirection`).
    pub direction: u8,
    /// Reserved alignment padding.
    pub reserved: [u8; 7],
}

/// Legacy v1.0 fault report delivered to the supervisor when an isolated driver exits unexpectedly.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoDriverFaultReport {
    /// Driver endpoint that terminated or became unresponsive.
    pub driver_endpoint: AbantoEndpointId,
    /// Fault code reported by kernel isolation layer.
    pub fault_code: u32,
    /// Legacy 32-bit truncated instruction pointer (use [`AbantoDriverFaultReportV2`] for full 64-bit).
    pub fault_ip: u32,
    /// Monotonic timestamp (nanoseconds) when the fault occurred.
    pub timestamp_ns: u64,
}

/// Canonical 64-bit driver fault report preventing `fault_ip` truncation across `x86_64`, `AArch64`, and `RISC-V 64`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoDriverFaultReportV2 {
    /// Driver endpoint that terminated or became unresponsive.
    pub driver_endpoint: AbantoEndpointId,
    /// Fault code reported by kernel isolation layer.
    pub fault_code: u32,
    /// Reserved flags/subcode field (0 in v1.1).
    pub fault_flags: u32,
    /// Full 64-bit architecture-neutral faulting instruction pointer (diagnostic only).
    pub fault_ip: u64,
    /// Monotonic timestamp (nanoseconds) when the fault occurred.
    pub timestamp_ns: u64,
}

// Compile-time wire layout assertions.
const _: [(); 32] = [(); size_of::<AbantoDriverManifest>()];
const _: [(); 32] = [(); size_of::<AbantoPlatformBusMatch>()];
const _: [(); 8] = [(); align_of::<AbantoPlatformBusMatch>()];
const _: [(); 32] = [(); size_of::<AbantoDmaBufferDesc>()];
const _: [(); 24] = [(); size_of::<AbantoDriverFaultReport>()];
const _: [(); 32] = [(); size_of::<AbantoDriverFaultReportV2>()];
const _: [(); 8] = [(); align_of::<AbantoDriverFaultReportV2>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fault_report_v2_preserves_full_64bit_ip() {
        let rep = AbantoDriverFaultReportV2 {
            driver_endpoint: AbantoEndpointId(9),
            fault_code: 0xDEAD,
            fault_flags: 0,
            fault_ip: 0xFFFF_8000_0040_1234,
            timestamp_ns: 123_456,
        };
        assert_eq!(rep.fault_ip >> 32, 0xFFFF_8000);
        assert_eq!(size_of::<AbantoDriverFaultReportV2>(), 32);
    }
}
