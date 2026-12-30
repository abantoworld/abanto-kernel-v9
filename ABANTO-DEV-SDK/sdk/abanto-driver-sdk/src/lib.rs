// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: abanto-driver-sdk
// Environment: #![no_std]
// Independence: Depends ONLY on abanto-driver-api & abanto-core-sdk (zero kernel internals).
// Status: AUTHORED (Physical hardware testing & HAL runtime pending Phase 3 & Phase 8)

//! Universal Driver SDK for `ABANTO-DRIVERS`.
//!
//! Provides `AbantoDriverManifest` builders, capability-validated DMA window
//! helpers, fault-report construction, and the [`AbantoDriver`] lifecycle trait
//! for building isolated user-domain drivers.

#![no_std]

pub use abanto_core_sdk::{
    is_page_aligned_nonzero, AbantoCapRights, AbantoCapToken, AbantoEndpointId, AbantoIpcError,
    AbantoKernelError, AbantoTransport,
};
pub use abanto_driver_api::{
    AbantoArchId, AbantoDmaBufferDesc, AbantoDmaDirection, AbantoDriverCategory, AbantoDriverFaultReport,
    AbantoDriverIsolation, AbantoDriverManifest, ABANTO_DRIVER_API_MAJOR, ABANTO_DRIVER_API_MINOR,
};

/// Magic signature matching `abanto-driver-api` manifest declaration ("ABND").
pub const ABANTO_DRIVER_MANIFEST_MAGIC: u32 = 0x4142_4E44;

/// Architecture bit for `x86_64` inside `AbantoDriverManifest.arch_mask`.
pub const ABANTO_DRV_ARCH_X86_64: u8 = 1 << 0;
/// Architecture bit for `AArch64` inside `AbantoDriverManifest.arch_mask`.
pub const ABANTO_DRV_ARCH_AARCH64: u8 = 1 << 1;
/// Architecture bit for `RISC-V 64` inside `AbantoDriverManifest.arch_mask`.
pub const ABANTO_DRV_ARCH_RISCV64: u8 = 1 << 2;

/// Lifecycle trait implemented by every isolated ABANTO hardware driver.
pub trait AbantoDriver {
    /// Returns the static versioned manifest describing hardware matching and caps.
    fn manifest(&self) -> AbantoDriverManifest;

    /// Initializes the driver inside its isolated protection domain.
    fn probe<T: AbantoTransport>(&mut self, transport: &mut T) -> Result<(), AbantoKernelError>;

    /// Processes a single incoming device request or interrupt notification.
    fn handle_event(&mut self, event_code: u32, payload: &[u8]) -> Result<usize, AbantoKernelError>;

    /// Cleanly quiesces the device before reload or domain teardown.
    fn shutdown(&mut self) -> Result<(), AbantoKernelError>;
}

/// Builder for a validated [`AbantoDriverManifest`].
pub const fn build_manifest(
    category: AbantoDriverCategory,
    isolation: AbantoDriverIsolation,
    arch_mask: u8,
    vendor_id: u32,
    device_id: u32,
    required_caps: u64,
) -> AbantoDriverManifest {
    AbantoDriverManifest {
        magic: ABANTO_DRIVER_MANIFEST_MAGIC,
        api_major: ABANTO_DRIVER_API_MAJOR,
        api_minor: ABANTO_DRIVER_API_MINOR,
        category: category as u16,
        isolation: isolation as u8,
        arch_mask,
        vendor_id,
        device_id,
        required_caps,
    }
}

/// Validates a driver manifest against the linked `abanto-driver-api` version.
pub const fn validate_manifest(m: &AbantoDriverManifest) -> Result<(), AbantoKernelError> {
    if m.magic != ABANTO_DRIVER_MANIFEST_MAGIC {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if m.api_major != ABANTO_DRIVER_API_MAJOR {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if m.arch_mask == 0 {
        return Err(AbantoKernelError::UnsupportedArch);
    }
    Ok(())
}

/// Constructs a page-aligned, capability-bound DMA buffer descriptor.
pub const fn build_dma_descriptor(
    io_addr: u64,
    byte_len: u64,
    window_cap: AbantoCapToken,
    direction: AbantoDmaDirection,
) -> Result<AbantoDmaBufferDesc, AbantoKernelError> {
    if window_cap.0 == 0 || !is_page_aligned_nonzero(byte_len) || (io_addr & 0xFFF) != 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    Ok(AbantoDmaBufferDesc {
        io_addr,
        byte_len,
        window_cap,
        direction: direction as u8,
        reserved: [0u8; 7],
    })
}

/// Builds a fault containment report delivered to the OS Device Manager supervisor.
pub const fn build_fault_report(
    driver_endpoint: AbantoEndpointId,
    fault_code: u32,
    fault_ip: u32,
    timestamp_ns: u64,
) -> AbantoDriverFaultReport {
    AbantoDriverFaultReport {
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
            AbantoDriverCategory::Keyboard,
            AbantoDriverIsolation::IsolatedDomain,
            ABANTO_DRV_ARCH_X86_64 | ABANTO_DRV_ARCH_AARCH64,
            0x0000,
            0x0001,
            AbantoCapRights::IRQ_BIND.0,
        );
        assert_eq!(validate_manifest(&m), Ok(()));

        let bad_dma = build_dma_descriptor(0x1001, 4096, AbantoCapToken(7), AbantoDmaDirection::FromDevice);
        assert_eq!(bad_dma, Err(AbantoKernelError::InvalidArgument));

        let ok_dma = build_dma_descriptor(0x2000, 4096, AbantoCapToken(7), AbantoDmaDirection::FromDevice);
        assert!(ok_dma.is_ok());
    }
}
