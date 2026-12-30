// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: auk-driver-sdk
// Environment: #![no_std]
// Independence: Depends ONLY on auk-driver-api & auk-core-sdk (zero kernel internals).
// Status: AUTHORED (Physical hardware testing & HAL runtime pending Phase 3 & Phase 8)

//! Universal Driver SDK for `ABANTO-DRIVERS`.
//!
//! Provides `AukDriverManifest` builders, capability-validated DMA window
//! helpers, fault-report construction, and the [`AukDriver`] lifecycle trait
//! for building isolated user-domain drivers.

#![no_std]

pub use auk_core_sdk::{
    is_page_aligned_nonzero, AukCapRights, AukCapToken, AukEndpointId, AukIpcError,
    AukKernelError, AukTransport,
};
pub use auk_driver_api::{
    AukArchId, AukDmaBufferDesc, AukDmaDirection, AukDriverCategory, AukDriverFaultReport,
    AukDriverIsolation, AukDriverManifest, AUK_DRIVER_API_MAJOR, AUK_DRIVER_API_MINOR,
};

/// Magic signature matching `auk-driver-api` manifest declaration ("AUKD").
pub const AUK_DRIVER_MANIFEST_MAGIC: u32 = 0x4155_4B44;

/// Architecture bit for `x86_64` inside `AukDriverManifest.arch_mask`.
pub const AUK_DRV_ARCH_X86_64: u8 = 1 << 0;
/// Architecture bit for `AArch64` inside `AukDriverManifest.arch_mask`.
pub const AUK_DRV_ARCH_AARCH64: u8 = 1 << 1;
/// Architecture bit for `RISC-V 64` inside `AukDriverManifest.arch_mask`.
pub const AUK_DRV_ARCH_RISCV64: u8 = 1 << 2;

/// Lifecycle trait implemented by every isolated ABANTO hardware driver.
pub trait AukDriver {
    /// Returns the static versioned manifest describing hardware matching and caps.
    fn manifest(&self) -> AukDriverManifest;

    /// Initializes the driver inside its isolated protection domain.
    fn probe<T: AukTransport>(&mut self, transport: &mut T) -> Result<(), AukKernelError>;

    /// Processes a single incoming device request or interrupt notification.
    fn handle_event(&mut self, event_code: u32, payload: &[u8]) -> Result<usize, AukKernelError>;

    /// Cleanly quiesces the device before reload or domain teardown.
    fn shutdown(&mut self) -> Result<(), AukKernelError>;
}

/// Builder for a validated [`AukDriverManifest`].
pub const fn build_manifest(
    category: AukDriverCategory,
    isolation: AukDriverIsolation,
    arch_mask: u8,
    vendor_id: u32,
    device_id: u32,
    required_caps: u64,
) -> AukDriverManifest {
    AukDriverManifest {
        magic: AUK_DRIVER_MANIFEST_MAGIC,
        api_major: AUK_DRIVER_API_MAJOR,
        api_minor: AUK_DRIVER_API_MINOR,
        category: category as u16,
        isolation: isolation as u8,
        arch_mask,
        vendor_id,
        device_id,
        required_caps,
    }
}

/// Validates a driver manifest against the linked `auk-driver-api` version.
pub const fn validate_manifest(m: &AukDriverManifest) -> Result<(), AukKernelError> {
    if m.magic != AUK_DRIVER_MANIFEST_MAGIC {
        return Err(AukKernelError::InvalidArgument);
    }
    if m.api_major != AUK_DRIVER_API_MAJOR {
        return Err(AukKernelError::InvalidArgument);
    }
    if m.arch_mask == 0 {
        return Err(AukKernelError::UnsupportedArch);
    }
    Ok(())
}

/// Constructs a page-aligned, capability-bound DMA buffer descriptor.
pub const fn build_dma_descriptor(
    io_addr: u64,
    byte_len: u64,
    window_cap: AukCapToken,
    direction: AukDmaDirection,
) -> Result<AukDmaBufferDesc, AukKernelError> {
    if window_cap.0 == 0 || !is_page_aligned_nonzero(byte_len) || (io_addr & 0xFFF) != 0 {
        return Err(AukKernelError::InvalidArgument);
    }
    Ok(AukDmaBufferDesc {
        io_addr,
        byte_len,
        window_cap,
        direction: direction as u8,
        reserved: [0u8; 7],
    })
}

/// Builds a fault containment report delivered to the OS Device Manager supervisor.
pub const fn build_fault_report(
    driver_endpoint: AukEndpointId,
    fault_code: u32,
    fault_ip: u32,
    timestamp_ns: u64,
) -> AukDriverFaultReport {
    AukDriverFaultReport {
        driver_endpoint,
        fault_code,
        fault_ip,
        timestamp_ns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_driver_manifest_and_dma() {
        let m = build_manifest(
            AukDriverCategory::Keyboard,
            AukDriverIsolation::IsolatedDomain,
            AUK_DRV_ARCH_X86_64 | AUK_DRV_ARCH_AARCH64,
            0x0000,
            0x0001,
            AukCapRights::IRQ_BIND.0,
        );
        assert_eq!(validate_manifest(&m), Ok(()));

        let bad_dma = build_dma_descriptor(0x1001, 4096, AukCapToken(7), AukDmaDirection::FromDevice);
        assert_eq!(bad_dma, Err(AukKernelError::InvalidArgument));

        let ok_dma = build_dma_descriptor(0x2000, 4096, AukCapToken(7), AukDmaDirection::FromDevice);
        assert!(ok_dma.is_ok());
    }
}
