// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Example: hello-world (Headless / CLI #![no_std] Application)
// Dependencies: abanto-core-sdk & abanto-app-sdk ONLY (zero GUI, zero kernel internals)
// Status: AUTHORED (Execution on real kernel pending Phase 2+; host unit test authored)

//! Minimal `#![no_std]` Hello World application for `ABANTO-OS`.

#![no_std]

use abanto_app_sdk::{
    build_pkg_header, build_service_register_msg, console_write_line, AbantoApp, AbantoAppContext,
    AbantoExitCode, AbantoPkgHeader, AbantoServiceRole, AbantoTransport, ABANTO_ARCH_MASK_AARCH64,
    ABANTO_ARCH_MASK_RISCV64, ABANTO_ARCH_MASK_X86_64, ABANTO_OS_API_MAJOR, ABANTO_OS_API_MINOR,
};

/// Greeting message emitted by the Hello World example.
pub const HELLO_MESSAGE: &str = "Hello from ABANTO Universal Kernel v9.0 (no_std app)";

/// Stateless Hello World application structure.
#[derive(Clone, Copy, Debug, Default)]
pub struct HelloWorldApp;

impl HelloWorldApp {
    /// Returns the portable `APKG` header advertising headless compatibility on all 3 arches.
    pub const fn package_header() -> AbantoPkgHeader {
        build_pkg_header(
            ABANTO_ARCH_MASK_X86_64 | ABANTO_ARCH_MASK_AARCH64 | ABANTO_ARCH_MASK_RISCV64,
            0,
            0,
            0,
            0,
            true,
            false,
        )
    }
}

impl AbantoApp for HelloWorldApp {
    fn name(&self) -> &'static str {
        "hello-world"
    }

    fn run<T: AbantoTransport>(&mut self, ctx: &AbantoAppContext, transport: &mut T) -> AbantoExitCode {
        let Ok(reg_msg) = build_service_register_msg(
            ctx,
            AbantoServiceRole::ProcessService,
            ABANTO_OS_API_MAJOR,
            ABANTO_OS_API_MINOR,
        ) else {
            return AbantoExitCode::BadConfig;
        };

        if transport.send(&reg_msg).is_err() {
            return AbantoExitCode::IpcFailure;
        }

        if console_write_line(transport, HELLO_MESSAGE).is_err() {
            return AbantoExitCode::IpcFailure;
        }

        AbantoExitCode::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_core_sdk::{AbantoCapToken, AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError, AbantoKernelError};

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

    impl AbantoTransport for LoopbackTransport {
        fn send(&mut self, envelope: &AbantoIpcEnvelope) -> Result<(), AbantoIpcError> {
            envelope.header.validate()?;
            self.sent_count += 1;
            Ok(())
        }

        fn receive(&mut self, _endpoint: AbantoEndpointId) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
            Err(AbantoIpcError::QueueFull)
        }

        fn diag_write(&mut self, message: &[u8]) -> Result<usize, AbantoKernelError> {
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
        let ctx = AbantoAppContext {
            self_endpoint: AbantoEndpointId(100),
            service_manager: AbantoEndpointId(2),
            service_cap: AbantoCapToken(11),
        };
        assert_eq!(app.run(&ctx, &mut tx), AbantoExitCode::Success);
        assert_eq!(tx.sent_count, 1);
        assert!(tx.log_buf[..tx.log_len].starts_with(HELLO_MESSAGE.as_bytes()));
    }
}
