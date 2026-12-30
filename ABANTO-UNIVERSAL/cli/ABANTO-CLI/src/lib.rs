// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Crate: abanto-cli (Independent Command Line Interface)
// Phase: Wave 2 Independent CLI — Original Structured Command Grammar
// Status: ZERO-HEAP #![no_std] FOUNDATION — Verb-target command parser and mode authorization
//         (interactive UART/console loop attaches once hardware entry links).

//! `ABANTO-CLI` independent command-line interface crate root.
//!
//! Operates in Normal, Administrative, Recovery, Debug, and Remote modes
//! without requiring `ASUTRA-GUI`.

#![no_std]

pub mod command;

pub use abanto_ipc_protocol::{AbantoEndpointId, AbantoIpcHeader};
pub use abanto_os_api::{AbantoServiceRole, AbantoVfsNodeKind};
pub use command::{parse_command, AbantoVerb, CliError, CliMode, ParsedCommand};
