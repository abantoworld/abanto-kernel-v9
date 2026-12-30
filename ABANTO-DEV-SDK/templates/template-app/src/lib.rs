// SPDX-License-Identifier: Apache-2.0 OR MIT
// Template: template-app (Headless / CLI #![no_std] Application)

#![no_std]

use auk_app_sdk::{console_write_line, AukApp, AukAppContext, AukExitCode, AukTransport};

/// Rename this struct to match your ABANTO application.
#[derive(Clone, Copy, Debug, Default)]
pub struct StarterApp;

impl AukApp for StarterApp {
    fn name(&self) -> &'static str {
        "starter-app"
    }

    fn run<T: AukTransport>(&mut self, _ctx: &AukAppContext, transport: &mut T) -> AukExitCode {
        match console_write_line(transport, "Starter ABANTO app ready.") {
            Ok(_) => AukExitCode::Success,
            Err(_) => AukExitCode::IpcFailure,
        }
    }
}
