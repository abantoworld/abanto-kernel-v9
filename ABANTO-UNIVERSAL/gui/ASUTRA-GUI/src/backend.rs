// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (`asutra-gui.aui`)

//! Platform backend abstraction separating GPU/display/input integration into
//! two independent adapters inside one `asutra-gui` crate:
//! - [`DirectKernelBackend`] (`backend-direct-kernel`): Mode 4 (`abanto-kernel.akb` + `asutra-gui.aui`, zero OS)
//! - [`OsAdapterBackend`] (`backend-os-adapter`): Mode 3 (integrated with `abanto-os.aos` via `abanto-os-api`)

use abanto_gui_api::{AbantoInputEvent, AbantoPixelFormat, AbantoSurfaceDesc, AbantoWindowMode};
use abanto_ipc_protocol::{AbantoCapToken, AbantoEndpointId, AbantoIpcError, AbantoSharedWindow};

/// Active runtime backend personality for `asutra-gui.aui`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsutraBackendMode {
    /// Mode 4: attaches directly to `abanto-kernel.akb` syscalls and display/HID leases.
    DirectKernel = 1,
    /// Mode 3: integrates with `abanto-os.aos` `SessionManager` and `DeviceManager`.
    OsIntegrated = 2,
}

/// Hardware display scanout lease metadata handed to the GPU-native compositor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayLeaseDescriptor {
    /// Exclusive `DISPLAY_OWN` capability token for the bound scanout head.
    pub lease_cap: AbantoCapToken,
    /// Shared framebuffer or GPU scanout aperture window.
    pub scanout_window: AbantoSharedWindow,
    /// Native output width in pixels.
    pub width_px: u32,
    /// Native output height in pixels.
    pub height_px: u32,
    /// Pixel encoding of the scanout buffer.
    pub pixel_format: AbantoPixelFormat,
}

/// Errors emitted by `ASUTRA-GUI` platform backend operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendError {
    /// Caller presented an empty or unauthorized capability token.
    MissingCapability,
    /// Display or shared surface geometry violated bounds or granule invariants.
    InvalidSurface(AbantoIpcError),
    /// Optional OS adapter session detached; caller should degrade or fall back.
    OsSessionDetached,
}

/// Architecture-neutral trait isolating `ASUTRA-GUI` compositor/WM from OS vs direct-kernel differences.
pub trait AsutraPlatformBackend {
    /// Returns which backend mode this adapter implements.
    fn mode(&self) -> AsutraBackendMode;

    /// Returns `true` when operating without any dependency on `abanto-os.aos`.
    fn is_os_independent(&self) -> bool;

    /// Validates an incoming shared-memory surface buffer descriptor against active bounds.
    fn validate_surface(&self, desc: &AbantoSurfaceDesc, granule_bytes: u64) -> Result<(), BackendError>;

    /// Accepts an input event routed from either kernel-spawned HID drivers (M4) or OS broker (M3).
    fn accept_input_event(&mut self, event: AbantoInputEvent) -> Result<(), BackendError>;
}

/// Direct Kernel backend (`Mode 4: abanto-kernel.akb + asutra-gui.aui` — zero `ABANTO-OS`).
#[cfg(feature = "backend-direct-kernel")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectKernelBackend {
    /// Endpoint bound to the kernel supervisor or direct boot display/HID channel.
    pub supervisor_endpoint: AbantoEndpointId,
    /// Required capability rights (`DISPLAY_OWN | INPUT_OWN`).
    pub granted_rights: abanto_kernel_abi::AbantoCapRights,
    /// Expected boot mode (`AbantoBootMode::DirectGuiMode`).
    pub boot_mode: abanto_kernel_abi::AbantoBootMode,
    /// Active single-owner display lease descriptor when bound.
    pub display_lease: Option<DisplayLeaseDescriptor>,
    /// Last accepted input event sequence timestamp.
    pub last_input_ns: u64,
}

#[cfg(feature = "backend-direct-kernel")]
impl DirectKernelBackend {
    /// Creates a Direct Kernel backend initialized for `AbantoBootMode::DirectGuiMode`.
    pub const fn new(
        supervisor_endpoint: AbantoEndpointId,
        granted_rights: abanto_kernel_abi::AbantoCapRights,
    ) -> Result<Self, BackendError> {
        let required = abanto_kernel_abi::AbantoCapRights(
            abanto_kernel_abi::AbantoCapRights::DISPLAY_OWN.0 | abanto_kernel_abi::AbantoCapRights::INPUT_OWN.0,
        );
        if !granted_rights.is_superset_of(required) {
            return Err(BackendError::MissingCapability);
        }
        Ok(Self {
            supervisor_endpoint,
            granted_rights,
            boot_mode: abanto_kernel_abi::AbantoBootMode::DirectGuiMode,
            display_lease: None,
            last_input_ns: 0,
        })
    }

    /// Returns the syscall ID used to claim the exclusive hardware scanout lease.
    #[inline]
    pub const fn display_acquire_syscall() -> abanto_kernel_abi::AbantoSyscallId {
        abanto_kernel_abi::AbantoSyscallId::DisplayMap
    }

    /// Binds an exclusive `DisplayLeaseDescriptor` obtained via `DisplayMap`.
    pub fn bind_display_lease(
        &mut self,
        lease: DisplayLeaseDescriptor,
        granule_bytes: u64,
    ) -> Result<(), BackendError> {
        if lease.lease_cap == AbantoCapToken::EMPTY || lease.width_px == 0 || lease.height_px == 0 {
            return Err(BackendError::MissingCapability);
        }
        lease
            .scanout_window
            .validate_for_granule(granule_bytes)
            .map_err(BackendError::InvalidSurface)?;
        self.display_lease = Some(lease);
        Ok(())
    }
}

#[cfg(feature = "backend-direct-kernel")]
impl AsutraPlatformBackend for DirectKernelBackend {
    #[inline]
    fn mode(&self) -> AsutraBackendMode {
        AsutraBackendMode::DirectKernel
    }

    #[inline]
    fn is_os_independent(&self) -> bool {
        true
    }

    fn validate_surface(&self, desc: &AbantoSurfaceDesc, granule_bytes: u64) -> Result<(), BackendError> {
        if desc.width_px == 0 || desc.height_px == 0 || desc.stride_bytes < desc.width_px.saturating_mul(4) {
            return Err(BackendError::InvalidSurface(AbantoIpcError::InvalidMemoryWindow));
        }
        if desc.window_mode > (AbantoWindowMode::SpatialPanel as u16) || desc.window_mode == 0 {
            return Err(BackendError::InvalidSurface(AbantoIpcError::PolicyViolation));
        }
        desc.frame_buffer
            .validate_for_granule(granule_bytes)
            .map_err(BackendError::InvalidSurface)
    }

    fn accept_input_event(&mut self, event: AbantoInputEvent) -> Result<(), BackendError> {
        self.last_input_ns = event.timestamp_ns;
        Ok(())
    }
}

/// Optional `ABANTO-OS` integration adapter (`Mode 3: .akb + .aos + .aui`).
#[cfg(feature = "backend-os-adapter")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsAdapterBackend {
    /// Endpoint registered with `ABANTO-OS` `SessionManager`.
    pub session_registration: abanto_os_api::AbantoServiceRegistration,
    /// True while the OS session IPC channel remains attached.
    pub os_attached: bool,
    /// Last accepted input event sequence timestamp.
    pub last_input_ns: u64,
}

#[cfg(feature = "backend-os-adapter")]
impl OsAdapterBackend {
    /// Binds to `ABANTO-OS` `SessionManager` via `abanto-os-api` IPC registration.
    pub const fn new(
        endpoint: AbantoEndpointId,
        authority_cap: AbantoCapToken,
    ) -> Result<Self, BackendError> {
        if authority_cap.0 == 0 || !endpoint.is_valid() {
            return Err(BackendError::MissingCapability);
        }
        Ok(Self {
            session_registration: abanto_os_api::AbantoServiceRegistration {
                role: abanto_os_api::AbantoServiceRole::SessionManager as u16,
                contract_major: abanto_os_api::ABANTO_OS_API_MAJOR,
                contract_minor: abanto_os_api::ABANTO_OS_API_MINOR,
                reserved: 0,
                endpoint,
                authority_cap,
            },
            os_attached: true,
            last_input_ns: 0,
        })
    }

    /// Marks the optional OS adapter detached without panicking (allows clean fallback).
    pub fn detach_os_session(&mut self) {
        self.os_attached = false;
    }
}

#[cfg(feature = "backend-os-adapter")]
impl AsutraPlatformBackend for OsAdapterBackend {
    #[inline]
    fn mode(&self) -> AsutraBackendMode {
        AsutraBackendMode::OsIntegrated
    }

    #[inline]
    fn is_os_independent(&self) -> bool {
        false
    }

    fn validate_surface(&self, desc: &AbantoSurfaceDesc, granule_bytes: u64) -> Result<(), BackendError> {
        if !self.os_attached {
            return Err(BackendError::OsSessionDetached);
        }
        if desc.width_px == 0 || desc.height_px == 0 || desc.stride_bytes < desc.width_px.saturating_mul(4) {
            return Err(BackendError::InvalidSurface(AbantoIpcError::InvalidMemoryWindow));
        }
        desc.frame_buffer
            .validate_for_granule(granule_bytes)
            .map_err(BackendError::InvalidSurface)
    }

    fn accept_input_event(&mut self, event: AbantoInputEvent) -> Result<(), BackendError> {
        if !self.os_attached {
            return Err(BackendError::OsSessionDetached);
        }
        self.last_input_ns = event.timestamp_ns;
        Ok(())
    }
}
