// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Contract: auk-driver-api v1.0.0
// Phase: Phase 1 — Foundation Contract (Original Design)
// Status: CONTRACT AUTHORED (Driver runtime implementations scheduled for Phase 3 & Phase 8)

//! Original driver lifecycle, hardware isolation, and DMA descriptor contract
//! for `ABANTO-DRIVERS`.

#![no_std]

pub use auk_ipc_protocol::AukEndpointId;
pub use auk_kernel_abi::{AukArchId, AukCapToken};

/// Major version of the universal driver API contract.
pub const AUK_DRIVER_API_MAJOR: u16 = 1;

/// Minor version of the universal driver API contract.
pub const AUK_DRIVER_API_MINOR: u16 = 0;

/// Supported independent driver categories in ABANTO-DRIVERS.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukDriverCategory {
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
pub enum AukDriverIsolation {
    /// Preferred mode: isolated user-space protection domain communicating via IPC.
    IsolatedDomain = 0,
    /// Restricted early-boot HAL module required before user domains start.
    EarlyHalModule = 1,
}

/// Static declaration block embedded inside every loadable AUK driver module.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukDriverManifest {
    /// Magic identifier ("AUKD").
    pub magic: u32,
    /// Expected `auk-driver-api` major version.
    pub api_major: u16,
    /// Expected `auk-driver-api` minor version.
    pub api_minor: u16,
    /// Driver category (`AukDriverCategory`).
    pub category: u16,
    /// Isolation domain (`AukDriverIsolation`).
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

/// Direction of a DMA buffer transfer verified through the HAL.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukDmaDirection {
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
pub struct AukDmaBufferDesc {
    /// I/O virtual address programmed into the device (never an unchecked raw pointer).
    pub io_addr: u64,
    /// Length of the mapped DMA buffer in bytes.
    pub byte_len: u64,
    /// Capability token proving ownership of this device DMA window.
    pub window_cap: AukCapToken,
    /// Transfer direction (`AukDmaDirection`).
    pub direction: u8,
    /// Reserved alignment padding.
    pub reserved: [u8; 7],
}

/// Fault report delivered to the supervisor when an isolated driver exits unexpectedly.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AukDriverFaultReport {
    /// Driver endpoint that terminated or became unresponsive.
    pub driver_endpoint: AukEndpointId,
    /// Fault code reported by kernel isolation layer.
    pub fault_code: u32,
    /// Architecture-specific faulting instruction pointer (diagnostic only).
    pub fault_ip: u32,
    /// Monotonic timestamp (nanoseconds) when the fault occurred.
    pub timestamp_ns: u64,
}
