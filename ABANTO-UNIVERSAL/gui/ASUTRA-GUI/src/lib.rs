// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AUK)
// Crate: asutra-gui (Independent Core 03)
// Phase: Phase 1 — Skeleton Only
// Status: NOT IMPLEMENTED — Display, renderer, compositor, window manager, and spatial 3D scheduled for Phase 6 & Phase 9.

//! `ASUTRA-GUI` independent graphical environment crate root.
//!
//! If `ASUTRA-GUI` terminates or is not loaded, `ABANTO-KERNEL` and `ABANTO-OS`
//! continue operating normally in CLI or headless mode.

#![no_std]

pub use auk_gui_api::{
    AukInputEvent, AukInputEventKind, AukPixelFormat, AukSpatialTransform, AukSurfaceDesc,
    AukSurfaceId, AukWindowMode, AUK_GUI_API_MAJOR, AUK_GUI_API_MINOR,
};
