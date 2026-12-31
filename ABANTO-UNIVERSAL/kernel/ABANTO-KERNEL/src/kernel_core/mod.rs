// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)

//! Shared architecture-neutral Kernel Core subsystems.
//!
//! Named `kernel_core` (rather than `core`) so Rust's built-in `core` crate
//! remains unshadowed throughout `abanto-kernel`.

pub mod abanto_bin;
pub mod abanto_bridge;
pub mod afs24;
pub mod allocator;
pub mod artifact;
pub mod diag;
pub mod domain;
pub mod grants;
pub mod ipc;
pub mod isolation_runtime;
pub mod kani_proofs;
pub mod memory;
pub mod paging;
pub mod runtime;
pub mod scheduler;
pub mod security;
pub mod smp;
pub mod syscall;
pub mod topology;
pub mod vfs_dispatch;
