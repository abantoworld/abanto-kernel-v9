// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (Independent Core 03 — `asutra-gui.aui`)
// Status: ZERO-HEAP #![no_std] FOUNDATION — Original Surface Graph, Compositor Planner,
//         and Dual Backend Traits (Mode 3 OS-integrated & Mode 4 Direct Kernel).

//! `ASUTRA-GUI` (`asutra-gui.aui`) independent GPU-native graphical engine crate root.
//!
//! Architecture guarantees:
//! - Supports OS-integrated (`feature = "backend-os-adapter"`, Mode 3) and
//!   Direct Kernel (`feature = "backend-direct-kernel"`, Mode 4) backends.
//! - Does NOT require `ABANTO-OS` unconditionally (`--no-default-features --features backend-direct-kernel`
//!   links zero `abanto-os-api` or `abanto-os` crates).
//! - If `ASUTRA-GUI` terminates or is not loaded, `ABANTO-KERNEL` and `ABANTO-OS`
//!   continue operating normally in CLI or headless mode.

#![no_std]

pub mod apm_ui;
pub mod asbc;
pub mod backend;
pub mod compositor;
pub mod surface;

#[cfg(feature = "backend-direct-kernel")]
pub mod direct_mode4;

pub use apm_ui::{
    AepLaunchRequest, ApmGuiCompositor, ApmUiEntry, AppLaunchError, LiveAepApp, MAX_APM_UI_ITEMS,
    MAX_LIVE_AEP_APPS, RUN_APP_LABEL,
};
pub use asbc::{
    AsbcChannel, AsbcDrawItem, AsbcFrame, GlassMaterial, ASBC_MAGIC, ASBC_SLOTS, MAX_ASBC_ITEMS,
};
pub use abanto_gui_api::{
    AbantoInputEvent, AbantoInputEventKind, AbantoPixelFormat, AbantoSpatialTransform, AbantoSurfaceDesc,
    AbantoSurfaceId, AbantoWindowMode, ABANTO_GUI_API_MAJOR, ABANTO_GUI_API_MINOR,
};
pub use backend::{AsutraBackendMode, AsutraPlatformBackend, BackendError, DisplayLeaseDescriptor};
pub use compositor::{plan_frame, CompositeLayer, FramePlan};
#[cfg(feature = "backend-direct-kernel")]
pub use direct_mode4::{Mode4DirectSession, Mode4SessionError};
pub use surface::{SurfaceError, SurfaceGraph, SurfaceNode, MAX_SURFACES};

#[cfg(feature = "backend-direct-kernel")]
pub use backend::DirectKernelBackend;
#[cfg(feature = "backend-os-adapter")]
pub use backend::OsAdapterBackend;

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_ipc_protocol::{AbantoCapToken, AbantoEndpointId, AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_WRITE};

    #[cfg(feature = "backend-direct-kernel")]
    #[test]
    fn direct_kernel_backend_runs_without_abanto_os() {
        let rights = abanto_kernel_abi::AbantoCapRights(
            abanto_kernel_abi::AbantoCapRights::DISPLAY_OWN.0 | abanto_kernel_abi::AbantoCapRights::INPUT_OWN.0,
        );
        let mut gui = DirectKernelBackend::new(AbantoEndpointId(4), rights).expect("caps valid");
        assert_eq!(gui.mode(), AsutraBackendMode::DirectKernel);
        assert!(gui.is_os_independent());
        assert_eq!(
            DirectKernelBackend::display_acquire_syscall(),
            abanto_kernel_abi::AbantoSyscallId::DisplayMap
        );

        let lease = DisplayLeaseDescriptor {
            lease_cap: AbantoCapToken(0x0001_0000_0000_0009),
            scanout_window: AbantoSharedWindow {
                region_handle: 7,
                byte_len: 1920 * 1080 * 4 + 4096 - ((1920 * 1080 * 4) % 4096),
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
            width_px: 1920,
            height_px: 1080,
            pixel_format: AbantoPixelFormat::Bgra8888,
        };
        gui.bind_display_lease(lease, 4096).expect("lease valid");
        gui.accept_input_event(AbantoInputEvent {
            surface_id: AbantoSurfaceId(1),
            timestamp_ns: 55_000,
            kind: AbantoInputEventKind::PointerMove as u16,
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
        let mut os_gui = OsAdapterBackend::new(AbantoEndpointId(8), AbantoCapToken(0x1_0000_0002))
            .expect("os registration valid");
        assert_eq!(os_gui.mode(), AsutraBackendMode::OsIntegrated);
        assert!(!os_gui.is_os_independent());
        os_gui.detach_os_session();
        let ev = AbantoInputEvent {
            surface_id: AbantoSurfaceId(1),
            timestamp_ns: 99,
            kind: AbantoInputEventKind::KeyEvent as u16,
            modifiers: 0,
            value_a: 65,
            value_b: 1,
            value_c: 0,
        };
        assert_eq!(os_gui.accept_input_event(ev), Err(BackendError::OsSessionDetached));
    }
}
