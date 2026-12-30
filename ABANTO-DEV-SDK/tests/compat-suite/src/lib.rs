// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: abanto-sdk-compat-suite
// Environment: #![no_std]
// Status: AUTHORED (Execution pending rustc/cargo on PC workstation)

//! ABI layout, contract version, and cross-crate compatibility verification
//! suite for `ABANTO-DEV-SDK` against `ABANTO-UNIVERSAL` contracts v1.0.0.

#![no_std]

use core::mem::{align_of, size_of};

use abanto_app_sdk::{
    AbantoPkgHeader, AbantoServiceRegistration, AbantoVfsNodeMeta, ABANTO_OS_API_MAJOR, ABANTO_PKG_HEADER_MAGIC,
};
use abanto_core_sdk::{
    AbantoBootDescriptor, AbantoIpcEnvelope, AbantoIpcHeader, AbantoMemoryRegion, AbantoSharedWindow,
    AbantoSyscallFrame, AbantoVersionOffer, ABANTO_IPC_ENVELOPE_MAGIC, ABANTO_IPC_VERSION_MAJOR,
    ABANTO_KERNEL_ABI_MAJOR,
};
use abanto_driver_sdk::{
    AbantoDmaBufferDesc, AbantoDriverFaultReport, AbantoDriverManifest, ABANTO_DRIVER_API_MAJOR,
    ABANTO_DRIVER_MANIFEST_MAGIC,
};
use abanto_gui_sdk::{
    AbantoInputEvent, AbantoSpatialTransform, AbantoSurfaceDesc, ABANTO_GUI_API_MAJOR,
};

// Compile-time ABI compatibility locks against ABANTO-UNIVERSAL v1.0 contracts.
const _: [(); 64] = [(); size_of::<AbantoIpcHeader>()];
const _: [(); 8] = [(); align_of::<AbantoIpcHeader>()];
const _: [(); 32] = [(); size_of::<AbantoSharedWindow>()];
const _: [(); 352] = [(); size_of::<AbantoIpcEnvelope>()];
const _: [(); 64] = [(); size_of::<AbantoBootDescriptor>()];
const _: [(); 24] = [(); size_of::<AbantoMemoryRegion>()];
const _: [(); 72] = [(); size_of::<AbantoSyscallFrame>()];
const _: [(); 32] = [(); size_of::<AbantoDriverManifest>()];
const _: [(); 32] = [(); size_of::<AbantoDmaBufferDesc>()];
const _: [(); 24] = [(); size_of::<AbantoDriverFaultReport>()];
const _: [(); 48] = [(); size_of::<AbantoVfsNodeMeta>()];
const _: [(); 40] = [(); size_of::<AbantoPkgHeader>()];
const _: [(); 24] = [(); size_of::<AbantoServiceRegistration>()];
const _: [(); 56] = [(); size_of::<AbantoSurfaceDesc>()];
const _: [(); 32] = [(); size_of::<AbantoInputEvent>()];
const _: [(); 16] = [(); size_of::<AbantoSpatialTransform>()];

/// Returns `true` if all five linked contracts report major version `1`.
pub const fn contracts_major_v1_compatible() -> bool {
    ABANTO_IPC_VERSION_MAJOR == 1
        && ABANTO_KERNEL_ABI_MAJOR == 1
        && ABANTO_OS_API_MAJOR == 1
        && ABANTO_GUI_API_MAJOR == 1
        && ABANTO_DRIVER_API_MAJOR == 1
        && ABANTO_IPC_ENVELOPE_MAGIC == 0x4142_4E39
        && ABANTO_PKG_HEADER_MAGIC == 0x4150_4B47
        && ABANTO_DRIVER_MANIFEST_MAGIC == 0x4142_4E44
}

/// Checks IPC version negotiation with a simulated peer version offer.
pub const fn check_peer_compatibility(major: u16, min_minor: u16, max_minor: u16) -> bool {
    let peer = AbantoVersionOffer {
        major,
        min_minor,
        max_minor,
        reserved: 0,
    };
    abanto_core_sdk::negotiate_ipc_version(peer).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_app_sdk::{AbantoApp, AbantoAppContext, AbantoExitCode};
    use abanto_core_sdk::{AbantoCapToken, AbantoEndpointId, AbantoIpcError, AbantoKernelError, AbantoTransport};
    use abanto_driver_sdk::AbantoDriver;
    use abanto_gui_sdk::AbantoSurfaceId;
    use example_hello_gui::HelloGuiWindow;
    use example_hello_world::HelloWorldApp;
    use example_sample_driver::SampleKeyboardDriver;

    struct SharedMockTransport {
        tx_count: usize,
        diag_bytes: usize,
    }

    impl AbantoTransport for SharedMockTransport {
        fn send(&mut self, envelope: &AbantoIpcEnvelope) -> Result<(), AbantoIpcError> {
            envelope.header.validate()?;
            self.tx_count += 1;
            Ok(())
        }
        fn receive(&mut self, _ep: AbantoEndpointId) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
            Err(AbantoIpcError::QueueFull)
        }
        fn diag_write(&mut self, message: &[u8]) -> Result<usize, AbantoKernelError> {
            self.diag_bytes += message.len();
            Ok(message.len())
        }
    }

    #[test]
    fn all_contract_versions_and_magics_match() {
        assert!(contracts_major_v1_compatible());
        assert!(check_peer_compatibility(1, 0, 2));
        assert!(!check_peer_compatibility(2, 0, 0));
    }

    #[test]
    fn all_three_reference_examples_interop_over_v1_contracts() {
        let mut tx = SharedMockTransport {
            tx_count: 0,
            diag_bytes: 0,
        };
        let ctx = AbantoAppContext {
            self_endpoint: AbantoEndpointId(10),
            service_manager: AbantoEndpointId(1),
            service_cap: AbantoCapToken(5),
        };

        let mut app = HelloWorldApp;
        assert_eq!(app.run(&ctx, &mut tx), AbantoExitCode::Success);

        let mut gui = HelloGuiWindow::new(AbantoSurfaceId(2));
        gui.commit(AbantoEndpointId(11), AbantoEndpointId(3), AbantoCapToken(6), &mut tx)
            .expect("gui commit valid");

        let mut drv = SampleKeyboardDriver::new();
        drv.probe(&mut tx).expect("driver probe valid");
        assert_eq!(drv.handle_event(1, &[0x2C]), Ok(1));

        assert_eq!(tx.tx_count, 2);
        assert!(tx.diag_bytes > 0);
    }
}
