// SPDX-License-Identifier: Apache-2.0 OR MIT
// Template: template-driver (Isolated #![no_std] Hardware Driver)

#![no_std]

use abanto_driver_sdk::{
    build_manifest, AbantoCapRights, AbantoDriver, AbantoDriverCategory, AbantoDriverIsolation,
    AbantoDriverManifest, AbantoKernelError, AbantoTransport, ABANTO_DRV_ARCH_X86_64,
};

/// Rename and customize this struct for your target hardware device.
#[derive(Clone, Copy, Debug, Default)]
pub struct StarterDriver;

impl AbantoDriver for StarterDriver {
    fn manifest(&self) -> AbantoDriverManifest {
        build_manifest(
            AbantoDriverCategory::Storage,
            AbantoDriverIsolation::IsolatedDomain,
            ABANTO_DRV_ARCH_X86_64,
            0x0000,
            0x0000,
            AbantoCapRights::DMA_MAP.0 | AbantoCapRights::IPC_SEND.0,
        )
    }

    fn probe<T: AbantoTransport>(&mut self, _transport: &mut T) -> Result<(), AbantoKernelError> {
        Ok(())
    }

    fn handle_event(&mut self, _event_code: u32, payload: &[u8]) -> Result<usize, AbantoKernelError> {
        Ok(payload.len())
    }

    fn shutdown(&mut self) -> Result<(), AbantoKernelError> {
        Ok(())
    }
}
