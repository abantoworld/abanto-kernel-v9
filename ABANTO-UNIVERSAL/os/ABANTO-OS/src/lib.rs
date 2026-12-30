// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Crate: abanto-os (Independent Core 02)
// Phase: Phase 1 — Skeleton Only
// Status: NOT IMPLEMENTED — System services, AUK-VFS/AFS, networking, and package manager scheduled for Phase 4.

//! `ABANTO-OS` independent operating system services layer.
//!
//! Headless-first guarantee: `abanto-os` never depends on `ASUTRA-GUI`.

#![no_std]

pub use auk_os_api::{
    AukNetProtocol, AukPkgHeader, AukServiceRegistration, AukServiceRole, AukVfsNodeKind,
    AukVfsNodeMeta, AUK_AFS_SUPER_MAGIC, AUK_OS_API_MAJOR, AUK_OS_API_MINOR, AUK_PKG_HEADER_MAGIC,
};
