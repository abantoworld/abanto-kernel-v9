// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: auk-app-sdk
// Environment: #![no_std]
// Independence: Headless-first — ZERO dependency on auk-gui-api or ASUTRA-GUI.
// Status: AUTHORED (rustc/cargo verification pending PC toolchain)

//! Application SDK for `ABANTO-OS`.
//!
//! Enables developers to write headless services, CLI utilities, and native
//! applications against `auk-os-api` v1.0 without assuming a graphical session.

#![no_std]

pub use auk_core_sdk::{
    AukCapToken, AukEndpointId, AukIpcEnvelope, AukIpcError, AukIpcKind, AukKernelError,
    AukTransport, EnvelopeBuilder,
};
pub use auk_os_api::{
    AukNetProtocol, AukPkgHeader, AukServiceRegistration, AukServiceRole, AukVfsNodeKind,
    AukVfsNodeMeta, AUK_AFS_SUPER_MAGIC, AUK_OS_API_MAJOR, AUK_OS_API_MINOR, AUK_PKG_HEADER_MAGIC,
};

/// Package flag indicating an application runs cleanly without ASUTRA-GUI.
pub const AUK_PKG_FLAG_HEADLESS_OK: u32 = 1 << 0;

/// Package flag indicating an application requests an ASUTRA-GUI session.
pub const AUK_PKG_FLAG_REQUIRES_GUI: u32 = 1 << 1;

/// Application architecture bitmask constants matching `AukPkgHeader.arch_mask`.
pub const AUK_ARCH_MASK_X86_64: u16 = 1 << 0;
/// ARM64 / AArch64 architecture bit.
pub const AUK_ARCH_MASK_AARCH64: u16 = 1 << 1;
/// RISC-V 64 architecture bit.
pub const AUK_ARCH_MASK_RISCV64: u16 = 1 << 2;

/// Well-known application opcode namespace for Service Manager registration.
pub const AUK_OS_OPCODE_REGISTER_SERVICE: u32 = 0x1001;

/// Well-known application opcode for querying AFS node metadata.
pub const AUK_OS_OPCODE_VFS_STAT: u32 = 0x2001;

/// Application exit status returned by [`AukApp::run`].
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AukExitCode {
    /// Normal successful exit.
    Success = 0,
    /// Invalid startup arguments or missing capability grant.
    BadConfig = 1,
    /// Transport or IPC communication error.
    IpcFailure = 2,
    /// Requested OS service was unavailable.
    ServiceUnavailable = 3,
}

/// Execution context supplied to every ABANTO native application.
#[derive(Clone, Copy, Debug)]
pub struct AukAppContext {
    /// Application's primary owned IPC endpoint.
    pub self_endpoint: AukEndpointId,
    /// Service Manager IPC endpoint used for role discovery.
    pub service_manager: AukEndpointId,
    /// Capability token authorizing calls to the Service Manager.
    pub service_cap: AukCapToken,
}

/// Lifecycle contract implemented by ABANTO headless and native applications.
pub trait AukApp {
    /// Human-readable application identifier (UTF-8 slice, zero heap allocation).
    fn name(&self) -> &'static str;

    /// Executes the application using the supplied context and abstract transport.
    fn run<T: AukTransport>(&mut self, ctx: &AukAppContext, transport: &mut T) -> AukExitCode;
}

/// Writes a UTF-8 line to the platform diagnostic output channel.
pub fn console_write_line<T: AukTransport>(transport: &mut T, text: &str) -> Result<usize, AukKernelError> {
    let n1 = transport.diag_write(text.as_bytes())?;
    let n2 = transport.diag_write(b"\n")?;
    Ok(n1 + n2)
}

/// Builds a validated [`AukPkgHeader`] for an `APKG` package manifest.
pub const fn build_pkg_header(
    arch_mask: u16,
    payload_bytes: u64,
    deps_offset: u64,
    signature_offset: u64,
    signature_bytes: u32,
    headless_ok: bool,
    requires_gui: bool,
) -> AukPkgHeader {
    let mut flags = 0u32;
    if headless_ok {
        flags |= AUK_PKG_FLAG_HEADLESS_OK;
    }
    if requires_gui {
        flags |= AUK_PKG_FLAG_REQUIRES_GUI;
    }
    AukPkgHeader {
        magic: AUK_PKG_HEADER_MAGIC,
        format_version: 1,
        arch_mask,
        payload_bytes,
        deps_offset,
        signature_offset,
        signature_bytes,
        flags,
    }
}

/// Encodes an [`AukServiceRegistration`] request into an IPC envelope targeting `ServiceManager`.
pub fn build_service_register_msg(
    ctx: &AukAppContext,
    role: AukServiceRole,
    contract_major: u16,
    contract_minor: u16,
) -> Result<AukIpcEnvelope, AukIpcError> {
    let mut payload = [0u8; 8];
    payload[0..2].copy_from_slice(&(role as u16).to_le_bytes());
    payload[2..4].copy_from_slice(&contract_major.to_le_bytes());
    payload[4..6].copy_from_slice(&contract_minor.to_le_bytes());

    EnvelopeBuilder::new(
        AukIpcKind::Request,
        ctx.self_endpoint,
        ctx.service_manager,
        AUK_OS_OPCODE_REGISTER_SERVICE,
    )
    .auth(ctx.service_cap)
    .attach_cap(ctx.service_cap)?
    .payload(&payload)?
    .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkg_header_sets_headless_flag() {
        let hdr = build_pkg_header(AUK_ARCH_MASK_X86_64, 4096, 128, 256, 64, true, false);
        assert_eq!(hdr.magic, AUK_PKG_HEADER_MAGIC);
        assert_eq!(hdr.flags & AUK_PKG_FLAG_HEADLESS_OK, AUK_PKG_FLAG_HEADLESS_OK);
        assert_eq!(hdr.flags & AUK_PKG_FLAG_REQUIRES_GUI, 0);
    }
}
