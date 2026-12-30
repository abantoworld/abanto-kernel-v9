// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Example: sample-driver (Isolated Virtual Keyboard Driver)
// Dependencies: abanto-core-sdk & abanto-driver-sdk ONLY (zero kernel internals)
// Status: AUTHORED (Software simulation only — real hardware PS/2 or USB HID testing pending Phase 3 & 8)

//! Reference `#![no_std]` isolated driver implementing [`AbantoDriver`].
//!
//! Buffers incoming scan-code bytes into a bounded ring without heap
//! allocation and demonstrates manifest validation, capability declarations,
//! DMA descriptor checks, and clean shutdown.

#![no_std]

use abanto_driver_sdk::{
    build_dma_descriptor, build_manifest, validate_manifest, AbantoCapRights, AbantoCapToken,
    AbantoDmaBufferDesc, AbantoDmaDirection, AbantoDriver, AbantoDriverCategory, AbantoDriverIsolation,
    AbantoDriverManifest, AbantoKernelError, AbantoTransport, ABANTO_DRV_ARCH_AARCH64, ABANTO_DRV_ARCH_RISCV64,
    ABANTO_DRV_ARCH_X86_64,
};

/// Fixed capacity of the driver's internal scan-code ring buffer.
pub const KEY_QUEUE_CAP: usize = 32;

/// Isolated virtual keyboard HID driver sample.
#[derive(Clone, Copy, Debug)]
pub struct SampleKeyboardDriver {
    active: bool,
    ring: [u8; KEY_QUEUE_CAP],
    count: usize,
    total_events: u64,
}

impl Default for SampleKeyboardDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl SampleKeyboardDriver {
    /// Creates an uninitialized keyboard driver instance.
    pub const fn new() -> Self {
        Self {
            active: false,
            ring: [0u8; KEY_QUEUE_CAP],
            count: 0,
            total_events: 0,
        }
    }

    /// Returns a validated sample DMA descriptor for a single 4 KiB event page.
    pub const fn sample_dma_window(io_addr: u64, cap: AbantoCapToken) -> Result<AbantoDmaBufferDesc, AbantoKernelError> {
        build_dma_descriptor(io_addr, 4096, cap, AbantoDmaDirection::FromDevice)
    }

    /// Number of queued scan-code bytes currently buffered.
    pub const fn buffered_bytes(&self) -> usize {
        self.count
    }

    /// Total events processed since probe.
    pub const fn total_events(&self) -> u64 {
        self.total_events
    }
}

impl AbantoDriver for SampleKeyboardDriver {
    fn manifest(&self) -> AbantoDriverManifest {
        build_manifest(
            AbantoDriverCategory::Keyboard,
            AbantoDriverIsolation::IsolatedDomain,
            ABANTO_DRV_ARCH_X86_64 | ABANTO_DRV_ARCH_AARCH64 | ABANTO_DRV_ARCH_RISCV64,
            0x0000,
            0xA001,
            AbantoCapRights::IRQ_BIND.0 | AbantoCapRights::IPC_SEND.0,
        )
    }

    fn probe<T: AbantoTransport>(&mut self, transport: &mut T) -> Result<(), AbantoKernelError> {
        validate_manifest(&self.manifest())?;
        self.active = true;
        let _ = transport.diag_write(b"sample-keyboard-driver: probed in isolated mode\n")?;
        Ok(())
    }

    fn handle_event(&mut self, _event_code: u32, payload: &[u8]) -> Result<usize, AbantoKernelError> {
        if !self.active {
            return Err(AbantoKernelError::Busy);
        }
        let space = KEY_QUEUE_CAP.saturating_sub(self.count);
        let n = space.min(payload.len());
        self.ring[self.count..self.count + n].copy_from_slice(&payload[..n]);
        self.count += n;
        self.total_events = self.total_events.saturating_add(1);
        Ok(n)
    }

    fn shutdown(&mut self) -> Result<(), AbantoKernelError> {
        self.active = false;
        self.count = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_core_sdk::{AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError};

    struct MockTx;
    impl AbantoTransport for MockTx {
        fn send(&mut self, _env: &AbantoIpcEnvelope) -> Result<(), AbantoIpcError> {
            Ok(())
        }
        fn receive(&mut self, _ep: AbantoEndpointId) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
            Err(AbantoIpcError::QueueFull)
        }
        fn diag_write(&mut self, msg: &[u8]) -> Result<usize, AbantoKernelError> {
            Ok(msg.len())
        }
    }

    #[test]
    fn sample_driver_lifecycle_and_dma() {
        let mut drv = SampleKeyboardDriver::new();
        let mut tx = MockTx;

        assert_eq!(drv.handle_event(1, &[0x1E]), Err(AbantoKernelError::Busy));
        drv.probe(&mut tx).expect("probe succeeds");
        assert_eq!(drv.handle_event(1, &[0x1E, 0x30]), Ok(2));
        assert_eq!(drv.buffered_bytes(), 2);
        assert_eq!(drv.total_events(), 1);
        assert!(SampleKeyboardDriver::sample_dma_window(0x4000, AbantoCapToken(3)).is_ok());

        drv.shutdown().expect("shutdown succeeds");
        assert_eq!(drv.buffered_bytes(), 0);
    }
}
