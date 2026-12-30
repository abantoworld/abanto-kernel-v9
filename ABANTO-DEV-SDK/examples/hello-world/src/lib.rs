// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Example: hello-world (Headless / CLI #![no_std] Application)
// Dependencies: auk-core-sdk & auk-app-sdk ONLY (zero GUI, zero kernel internals)
// Status: AUTHORED (Execution on real kernel pending Phase 2+; host unit test authored)

//! Minimal `#![no_std]` Hello World application for `ABANTO-OS`.

#![no_std]

use auk_app_sdk::{
    build_pkg_header, build_service_register_msg, console_write_line, AukApp, AukAppContext,
    AukExitCode, AukPkgHeader, AukServiceRole, AukTransport, AUK_ARCH_MASK_AARCH64,
    AUK_ARCH_MASK_RISCV64, AUK_ARCH_MASK_X86_64, AUK_OS_API_MAJOR, AUK_OS_API_MINOR,
};

/// Greeting message emitted by the Hello World example.
pub const HELLO_MESSAGE: &str = "Hello from ABANTO Universal Kernel v9.0 (no_std app)";

/// Stateless Hello World application structure.
#[derive(Clone, Copy, Debug, Default)]
pub struct HelloWorldApp;

impl HelloWorldApp {
    /// Returns the portable `APKG` header advertising headless compatibility on all 3 arches.
    pub const fn package_header() -> AukPkgHeader {
        build_pkg_header(
            AUK_ARCH_MASK_X86_64 | AUK_ARCH_MASK_AARCH64 | AUK_ARCH_MASK_RISCV64,
            0,
            0,
            0,
            0,
            true,
            false,
        )
    }
}

impl AukApp for HelloWorldApp {
    fn name(&self) -> &'static str {
        "hello-world"
    }

    fn run<T: AukTransport>(&mut self, ctx: &AukAppContext, transport: &mut T) -> AukExitCode {
        let Ok(reg_msg) = build_service_register_msg(
            ctx,
            AukServiceRole::ProcessService,
            AUK_OS_API_MAJOR,
            AUK_OS_API_MINOR,
        ) else {
            return AukExitCode::BadConfig;
        };

        if transport.send(&reg_msg).is_err() {
            return AukExitCode::IpcFailure;
        }

        if console_write_line(transport, HELLO_MESSAGE).is_err() {
            return AukExitCode::IpcFailure;
        }

        AukExitCode::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use auk_core_sdk::{AukCapToken, AukEndpointId, AukIpcEnvelope, AukIpcError, AukKernelError};

    struct LoopbackTransport {
        sent_count: usize,
        log_buf: [u8; 128],
        log_len: usize,
    }

    impl LoopbackTransport {
        fn new() -> Self {
            Self {
                sent_count: 0,
                log_buf: [0u8; 128],
                log_len: 0,
            }
        }
    }

    impl AukTransport for LoopbackTransport {
        fn send(&mut self, envelope: &AukIpcEnvelope) -> Result<(), AukIpcError> {
            envelope.header.validate()?;
            self.sent_count += 1;
            Ok(())
        }

        fn receive(&mut self, _endpoint: AukEndpointId) -> Result<AukIpcEnvelope, AukIpcError> {
            Err(AukIpcError::QueueFull)
        }

        fn diag_write(&mut self, message: &[u8]) -> Result<usize, AukKernelError> {
            let avail = self.log_buf.len().saturating_sub(self.log_len);
            let n = avail.min(message.len());
            self.log_buf[self.log_len..self.log_len + n].copy_from_slice(&message[..n]);
            self.log_len += n;
            Ok(n)
        }
    }

    #[test]
    fn hello_world_registers_and_prints() {
        let mut app = HelloWorldApp;
        let mut tx = LoopbackTransport::new();
        let ctx = AukAppContext {
            self_endpoint: AukEndpointId(100),
            service_manager: AukEndpointId(2),
            service_cap: AukCapToken(11),
        };
        assert_eq!(app.run(&ctx, &mut tx), AukExitCode::Success);
        assert_eq!(tx.sent_count, 1);
        assert!(tx.log_buf[..tx.log_len].starts_with(HELLO_MESSAGE.as_bytes()));
    }
}
