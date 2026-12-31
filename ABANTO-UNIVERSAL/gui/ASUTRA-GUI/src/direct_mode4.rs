// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (`asutra-gui.aui` · AUI8 · Ring-3 · Mode 4 Direct Kernel)
// Environment: #![no_std], zero unsafe, zero alloc, zero ABANTO-OS dependency

//! **Mode 4 Direct-Boot Session** bridging `asutra-gui.aui` directly to
//! `abanto-kernel.akb` ABI/IPC, isolated `abanto-gpu.adm` / `abanto-input.adm`
//! capability grants, and a sandboxed live **`.aep` (`AEP8`)** application.
//!
//! Compiles cleanly under `--no-default-features --features backend-direct-kernel`
//! proving **OS ≠ Kernel**, **Kernel ≠ GUI**, and **Apps ≠ OS**.

use abanto_gui_api::AbantoSurfaceDesc;
use abanto_ipc_protocol::AbantoEndpointId;
use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoCapRights, AbantoEnvelope8, AbantoKernelError, Aep8SandboxManifest,
    AEP8_FLAG_DIRECT_GUI_OK,
};

use crate::apm_ui::{AepLaunchRequest, ApmGuiCompositor, AppLaunchError};
use crate::asbc::AsbcFrame;
use crate::backend::{
    AsutraPlatformBackend, BackendError, DirectKernelBackend, DisplayLeaseDescriptor,
};
use crate::compositor::FramePlan;

/// Errors emitted during Mode 4 OS-free boot and live `AEP8` app launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode4SessionError {
    /// Underlying `DirectKernelBackend` capability or lease error.
    Backend(BackendError),
    /// Invalid `AEP8` 32-byte envelope or sandbox escalation attempt.
    Sandbox(AbantoKernelError),
    /// `apm` launcher or live compositor rejection.
    Launch(AppLaunchError),
    /// `AEP8` app did not declare [`AEP8_FLAG_DIRECT_GUI_OK`].
    DirectGuiNotSupported,
}

/// Complete Mode 4 Direct-Boot GUI session hosting live sandboxed `.aep` (`AEP8`) apps.
#[derive(Debug)]
pub struct Mode4DirectSession {
    /// OS-free Direct Kernel backend (`DISPLAY_OWN | INPUT_OWN`).
    pub backend: DirectKernelBackend,
    /// Bound `abanto-gpu.adm` (`ADM8`) driver IPC endpoint.
    pub gpu_driver_endpoint: AbantoEndpointId,
    /// Bound `abanto-input.adm` (`ADM8`) driver IPC endpoint.
    pub input_driver_endpoint: AbantoEndpointId,
    /// Integrated `apm` glass UI manager, `> RUN APP` launcher, and live compositor.
    pub compositor: ApmGuiCompositor,
}

impl Mode4DirectSession {
    /// Initializes a Mode 4 Direct-Boot GUI session using zero `abanto-os.aos` dependencies.
    pub fn new(
        supervisor_endpoint: AbantoEndpointId,
        gpu_driver_endpoint: AbantoEndpointId,
        input_driver_endpoint: AbantoEndpointId,
        granted_rights: AbantoCapRights,
        display_lease: DisplayLeaseDescriptor,
        granule_bytes: u64,
    ) -> Result<Self, Mode4SessionError> {
        if !gpu_driver_endpoint.is_valid() || !input_driver_endpoint.is_valid() {
            return Err(Mode4SessionError::Backend(BackendError::MissingCapability));
        }
        let mut backend = DirectKernelBackend::new(supervisor_endpoint, granted_rights)
            .map_err(Mode4SessionError::Backend)?;
        backend
            .bind_display_lease(display_lease, granule_bytes)
            .map_err(Mode4SessionError::Backend)?;

        Ok(Self {
            backend,
            gpu_driver_endpoint,
            input_driver_endpoint,
            compositor: ApmGuiCompositor::new(),
        })
    }

    /// Returns `true` unconditionally in Mode 4 (zero `abanto-os.aos` dependency).
    #[inline]
    pub fn is_os_free(&self) -> bool {
        self.backend.is_os_independent()
    }

    /// Validates a 32-byte `AEP8` envelope + sandbox manifest, registers it in `apm`,
    /// invokes **`> RUN APP`**, attaches a live compositor surface, and returns the
    /// rendered glass [`AsbcFrame`] plus back-to-front [`FramePlan`].
    #[allow(clippy::too_many_arguments)]
    pub fn launch_sandboxed_aep8(
        &mut self,
        package_name: &[u8],
        aep_env: &AbantoEnvelope8,
        aep_total_bytes: u64,
        sandbox: &Aep8SandboxManifest,
        surface_desc: AbantoSurfaceDesc,
        granule_bytes: u64,
        sequence: u64,
    ) -> Result<(AepLaunchRequest, AsbcFrame, FramePlan), Mode4SessionError> {
        let kind = aep_env
            .validate(aep_total_bytes)
            .map_err(Mode4SessionError::Sandbox)?;
        if !matches!(kind, AbantoArtifact8Kind::PackageAep8) {
            return Err(Mode4SessionError::Sandbox(AbantoKernelError::InvalidArgument));
        }
        sandbox.validate().map_err(Mode4SessionError::Sandbox)?;
        if (sandbox.flags & AEP8_FLAG_DIRECT_GUI_OK) == 0 {
            return Err(Mode4SessionError::DirectGuiNotSupported);
        }

        self.backend
            .validate_surface(&surface_desc, granule_bytes)
            .map_err(Mode4SessionError::Backend)?;

        self.compositor
            .add_package_entry(sandbox.app_id, package_name)
            .map_err(Mode4SessionError::Launch)?;
        let launch = self
            .compositor
            .run_app(sandbox.app_id, surface_desc, granule_bytes)
            .map_err(Mode4SessionError::Launch)?;
        let frame = self.compositor.build_asbc_glass_frame(sequence);
        let plan = self.compositor.compose_live();
        Ok((launch, frame, plan))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_gui_api::{AbantoPixelFormat, AbantoWindowMode};
    use abanto_ipc_protocol::{
        AbantoCapToken, AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_WRITE,
    };
    use abanto_kernel_abi::{
        ABANTO_KERNEL_ABI_MINOR, AEP8_FLAG_EPHEMERAL, ENV8_ARCH_ALL, ENV8_FLAG_ISOLATED_PIE,
    };

    fn sample_lease() -> DisplayLeaseDescriptor {
        DisplayLeaseDescriptor {
            lease_cap: AbantoCapToken(0x0100_0001),
            scanout_window: AbantoSharedWindow {
                region_handle: 1,
                byte_len: 1920 * 1080 * 4 + 4096,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
            width_px: 1920,
            height_px: 1080,
            pixel_format: AbantoPixelFormat::Bgra8888,
        }
    }

    fn sample_surface() -> AbantoSurfaceDesc {
        AbantoSurfaceDesc {
            surface_id: abanto_gui_api::AbantoSurfaceId(0),
            width_px: 800,
            height_px: 520,
            stride_bytes: 800 * 4,
            pixel_format: AbantoPixelFormat::Bgra8888 as u16,
            window_mode: AbantoWindowMode::Floating as u16,
            frame_buffer: AbantoSharedWindow {
                region_handle: 9,
                byte_len: 1_667_072,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
        }
    }

    #[test]
    fn boots_mode4_direct_gui_and_runs_sandboxed_aep8_app_without_os() {
        let gui_rights = AbantoCapRights(
            AbantoCapRights::DISPLAY_OWN.0 | AbantoCapRights::INPUT_OWN.0,
        );
        let mut session = Mode4DirectSession::new(
            AbantoEndpointId(1),
            AbantoEndpointId(2),
            AbantoEndpointId(3),
            gui_rights,
            sample_lease(),
            4096,
        )
        .expect("mode 4 session ready");
        assert!(session.is_os_free());

        let app_env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::PackageAep8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_ISOLATED_PIE,
            ABANTO_KERNEL_ABI_MINOR,
            4096,
            4128,
            64,
        );
        let sandbox = Aep8SandboxManifest::new(
            11,
            AEP8_FLAG_DIRECT_GUI_OK | AEP8_FLAG_EPHEMERAL,
            0,
            AbantoCapRights::READ.0 | AbantoCapRights::EXECUTE.0 | AbantoCapRights::IPC_SEND.0,
            32,
            1,
        );

        let (_req, frame, plan) = session
            .launch_sandboxed_aep8(
                b"hello.aep",
                &app_env,
                32 + 4096 + 64,
                &sandbox,
                sample_surface(),
                4096,
                1,
            )
            .expect("live aep8 launch ok");
        assert_eq!(frame.item_count, 1);
        assert_eq!(plan.layer_count, 1);

        // Escalated AEP8 app requesting MMIO_MAP must be denied cleanly.
        let mut bad_sandbox = sandbox;
        bad_sandbox.requested_caps |= AbantoCapRights::MMIO_MAP.0;
        assert!(matches!(
            session.launch_sandboxed_aep8(
                b"bad.aep",
                &app_env,
                32 + 4096 + 64,
                &bad_sandbox,
                sample_surface(),
                4096,
                2,
            ),
            Err(Mode4SessionError::Sandbox(AbantoKernelError::CapabilityDenied))
        ));
    }
}
