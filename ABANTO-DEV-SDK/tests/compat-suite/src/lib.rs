// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: auk-sdk-compat-suite
// Environment: #![no_std]
// Status: AUTHORED (Execution pending rustc/cargo on PC workstation)

//! ABI layout, contract version, and cross-crate compatibility verification
//! suite for `ABANTO-DEV-SDK` against `ABANTO-UNIVERSAL` contracts v1.0.0.

#![no_std]

use core::mem::{align_of, size_of};

use auk_app_sdk::{
    AukPkgHeader, AukServiceRegistration, AukVfsNodeMeta, AUK_OS_API_MAJOR, AUK_PKG_HEADER_MAGIC,
};
use auk_core_sdk::{
    AukBootDescriptor, AukIpcEnvelope, AukIpcHeader, AukMemoryRegion, AukSharedWindow,
    AukSyscallFrame, AukVersionOffer, AUK_IPC_ENVELOPE_MAGIC, AUK_IPC_VERSION_MAJOR,
    AUK_KERNEL_ABI_MAJOR,
};
use auk_driver_sdk::{
    AukDmaBufferDesc, AukDriverFaultReport, AukDriverManifest, AUK_DRIVER_API_MAJOR,
    AUK_DRIVER_MANIFEST_MAGIC,
};
use auk_gui_sdk::{
    AukInputEvent, AukSpatialTransform, AukSurfaceDesc, AUK_GUI_API_MAJOR,
};

// Compile-time ABI compatibility locks against ABANTO-UNIVERSAL v1.0 contracts.
const _: [(); 64] = [(); size_of::<AukIpcHeader>()];
const _: [(); 8] = [(); align_of::<AukIpcHeader>()];
const _: [(); 32] = [(); size_of::<AukSharedWindow>()];
const _: [(); 352] = [(); size_of::<AukIpcEnvelope>()];
const _: [(); 64] = [(); size_of::<AukBootDescriptor>()];
const _: [(); 24] = [(); size_of::<AukMemoryRegion>()];
const _: [(); 72] = [(); size_of::<AukSyscallFrame>()];
const _: [(); 32] = [(); size_of::<AukDriverManifest>()];
const _: [(); 32] = [(); size_of::<AukDmaBufferDesc>()];
const _: [(); 24] = [(); size_of::<AukDriverFaultReport>()];
const _: [(); 48] = [(); size_of::<AukVfsNodeMeta>()];
const _: [(); 40] = [(); size_of::<AukPkgHeader>()];
const _: [(); 24] = [(); size_of::<AukServiceRegistration>()];
const _: [(); 56] = [(); size_of::<AukSurfaceDesc>()];
const _: [(); 32] = [(); size_of::<AukInputEvent>()];
const _: [(); 16] = [(); size_of::<AukSpatialTransform>()];

/// Returns `true` if all five linked contracts report major version `1`.
pub const fn contracts_major_v1_compatible() -> bool {
    AUK_IPC_VERSION_MAJOR == 1
        && AUK_KERNEL_ABI_MAJOR == 1
        && AUK_OS_API_MAJOR == 1
        && AUK_GUI_API_MAJOR == 1
        && AUK_DRIVER_API_MAJOR == 1
        && AUK_IPC_ENVELOPE_MAGIC == 0x4155_4B39
        && AUK_PKG_HEADER_MAGIC == 0x4150_4B47
        && AUK_DRIVER_MANIFEST_MAGIC == 0x4155_4B44
}

/// Checks IPC version negotiation with a simulated peer version offer.
pub const fn check_peer_compatibility(major: u16, min_minor: u16, max_minor: u16) -> bool {
    let peer = AukVersionOffer {
        major,
        min_minor,
        max_minor,
        reserved: 0,
    };
    auk_core_sdk::negotiate_ipc_version(peer).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use auk_app_sdk::{AukApp, AukAppContext, AukExitCode};
    use auk_core_sdk::{AukCapToken, AukEndpointId, AukIpcError, AukKernelError, AukTransport};
    use auk_driver_sdk::AukDriver;
    use auk_gui_sdk::AukSurfaceId;
    use example_hello_gui::HelloGuiWindow;
    use example_hello_world::HelloWorldApp;
    use example_sample_driver::SampleKeyboardDriver;

    struct SharedMockTransport {
        tx_count: usize,
        diag_bytes: usize,
    }

    impl AukTransport for SharedMockTransport {
        fn send(&mut self, envelope: &AukIpcEnvelope) -> Result<(), AukIpcError> {
            envelope.header.validate()?;
            self.tx_count += 1;
            Ok(())
        }
        fn receive(&mut self, _ep: AukEndpointId) -> Result<AukIpcEnvelope, AukIpcError> {
            Err(AukIpcError::QueueFull)
        }
        fn diag_write(&mut self, message: &[u8]) -> Result<usize, AukKernelError> {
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
        let ctx = AukAppContext {
            self_endpoint: AukEndpointId(10),
            service_manager: AukEndpointId(1),
            service_cap: AukCapToken(5),
        };

        let mut app = HelloWorldApp;
        assert_eq!(app.run(&ctx, &mut tx), AukExitCode::Success);

        let mut gui = HelloGuiWindow::new(AukSurfaceId(2));
        gui.commit(AukEndpointId(11), AukEndpointId(3), AukCapToken(6), &mut tx)
            .expect("gui commit valid");

        let mut drv = SampleKeyboardDriver::new();
        drv.probe(&mut tx).expect("driver probe valid");
        assert_eq!(drv.handle_event(1, &[0x2C]), Ok(1));

        assert_eq!(tx.tx_count, 2);
        assert!(tx.diag_bytes > 0);
    }
}
