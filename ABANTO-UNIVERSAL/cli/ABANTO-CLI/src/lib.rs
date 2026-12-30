// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Crate: abanto-cli (Independent Command Line Interface)
// Phase: Phase 1 — Skeleton Only
// Status: NOT IMPLEMENTED — Original shell, command interpreter, scripting engine, and recovery console scheduled for Phase 5.

//! `ABANTO-CLI` independent command-line interface crate root.
//!
//! Operates in Normal, Administrative, Recovery, Debug, and Remote modes
//! without requiring `ASUTRA-GUI`.

#![no_std]

pub use auk_ipc_protocol::{AukEndpointId, AukIpcHeader};
pub use auk_os_api::{AukServiceRole, AukVfsNodeKind};
