// SPDX-License-Identifier: Apache-2.0 OR MIT
// Template: template-driver (Isolated #![no_std] Hardware Driver)

#![no_std]

use auk_driver_sdk::{
    build_manifest, AukCapRights, AukDriver, AukDriverCategory, AukDriverIsolation,
    AukDriverManifest, AukKernelError, AukTransport, AUK_DRV_ARCH_X86_64,
};

/// Rename and customize this struct for your target hardware device.
#[derive(Clone, Copy, Debug, Default)]
pub struct StarterDriver;

impl AukDriver for StarterDriver {
    fn manifest(&self) -> AukDriverManifest {
        build_manifest(
            AukDriverCategory::Storage,
            AukDriverIsolation::IsolatedDomain,
            AUK_DRV_ARCH_X86_64,
            0x0000,
            0x0000,
            AukCapRights::DMA_MAP.0 | AukCapRights::IPC_SEND.0,
        )
    }

    fn probe<T: AukTransport>(&mut self, _transport: &mut T) -> Result<(), AukKernelError> {
        Ok(())
    }

    fn handle_event(&mut self, _event_code: u32, payload: &[u8]) -> Result<usize, AukKernelError> {
        Ok(payload.len())
    }

    fn shutdown(&mut self) -> Result<(), AukKernelError> {
        Ok(())
    }
}
