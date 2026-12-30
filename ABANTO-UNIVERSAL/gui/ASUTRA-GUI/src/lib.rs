// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (Independent Core 03 — `asutra-gui.aui`)
// Status: FOUNDATION BACKEND TRAIT — Full GPU/compositor/WM pipeline scheduled for Phase 6 & Phase 9.

//! `ASUTRA-GUI` (`asutra-gui.aui`) independent GPU-native graphical engine crate root.
//!
//! Architecture guarantees:
//! - Supports OS-integrated (`feature = "backend-os-adapter"`, Mode 3) and
//!   Direct Kernel (`feature = "backend-direct-kernel"`, Mode 4) backends.
//! - Does NOT require `ABANTO-OS` unconditionally (`--no-default-features --features backend-direct-kernel`
//!   links zero `auk-os-api` or `abanto-os` crates).
//! - If `ASUTRA-GUI` terminates or is not loaded, `ABANTO-KERNEL` and `ABANTO-OS`
//!   continue operating normally in CLI or headless mode.

#![no_std]

pub mod backend;

pub use auk_gui_api::{
    AukInputEvent, AukInputEventKind, AukPixelFormat, AukSpatialTransform, AukSurfaceDesc,
    AukSurfaceId, AukWindowMode, AUK_GUI_API_MAJOR, AUK_GUI_API_MINOR,
};
pub use backend::{AsutraBackendMode, AsutraPlatformBackend, BackendError, DisplayLeaseDescriptor};

#[cfg(feature = "backend-direct-kernel")]
pub use backend::DirectKernelBackend;
#[cfg(feature = "backend-os-adapter")]
pub use backend::OsAdapterBackend;

#[cfg(test)]
mod tests {
    use super::*;
    use auk_ipc_protocol::{AukCapToken, AukEndpointId, AukSharedWindow, AUK_SHMEM_FLAG_READ, AUK_SHMEM_FLAG_WRITE};

    #[cfg(feature = "backend-direct-kernel")]
    #[test]
    fn direct_kernel_backend_runs_without_abanto_os() {
        let rights = auk_kernel_abi::AukCapRights(
            auk_kernel_abi::AukCapRights::DISPLAY_OWN.0 | auk_kernel_abi::AukCapRights::INPUT_OWN.0,
        );
        let mut gui = DirectKernelBackend::new(AukEndpointId(4), rights).expect("caps valid");
        assert_eq!(gui.mode(), AsutraBackendMode::DirectKernel);
        assert!(gui.is_os_independent());
        assert_eq!(
            DirectKernelBackend::display_acquire_syscall(),
            auk_kernel_abi::AukSyscallId::DisplayMap
        );

        let lease = DisplayLeaseDescriptor {
            lease_cap: AukCapToken(0x0001_0000_0000_0009),
            scanout_window: AukSharedWindow {
                region_handle: 7,
                byte_len: 1920 * 1080 * 4 + 4096 - ((1920 * 1080 * 4) % 4096),
                offset: 0,
                access_flags: AUK_SHMEM_FLAG_READ | AUK_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
            width_px: 1920,
            height_px: 1080,
            pixel_format: AukPixelFormat::Bgra8888,
        };
        gui.bind_display_lease(lease, 4096).expect("lease valid");
        gui.accept_input_event(AukInputEvent {
            surface_id: AukSurfaceId(1),
            timestamp_ns: 55_000,
            kind: AukInputEventKind::PointerMove as u16,
            modifiers: 0,
            value_a: 100,
            value_b: 200,
            value_c: 0,
        })
        .expect("input accepted");
        assert_eq!(gui.last_input_ns, 55_000);
    }

    #[cfg(feature = "backend-os-adapter")]
    #[test]
    fn os_adapter_detaches_cleanly_without_panic() {
        let mut os_gui = OsAdapterBackend::new(AukEndpointId(8), AukCapToken(0x1_0000_0002))
            .expect("os registration valid");
        assert_eq!(os_gui.mode(), AsutraBackendMode::OsIntegrated);
        assert!(!os_gui.is_os_independent());
        os_gui.detach_os_session();
        let ev = AukInputEvent {
            surface_id: AukSurfaceId(1),
            timestamp_ns: 99,
            kind: AukInputEventKind::KeyEvent as u16,
            modifiers: 0,
            value_a: 65,
            value_b: 1,
            value_c: 0,
        };
        assert_eq!(os_gui.accept_input_event(ev), Err(BackendError::OsSessionDetached));
    }
}
