// SPDX-License-Identifier: Apache-2.0 OR MIT
// Template: template-app (Headless / CLI #![no_std] Application)

#![no_std]

use abanto_app_sdk::{console_write_line, AbantoApp, AbantoAppContext, AbantoExitCode, AbantoTransport};

/// Rename this struct to match your ABANTO application.
#[derive(Clone, Copy, Debug, Default)]
pub struct StarterApp;

impl AbantoApp for StarterApp {
    fn name(&self) -> &'static str {
        "starter-app"
    }

    fn run<T: AbantoTransport>(&mut self, _ctx: &AbantoAppContext, transport: &mut T) -> AbantoExitCode {
        match console_write_line(transport, "Starter ABANTO app ready.") {
            Ok(_) => AbantoExitCode::Success,
            Err(_) => AbantoExitCode::IpcFailure,
        }
    }
}
