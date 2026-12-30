// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO UNIVERSAL KERNEL V9.0 (AK)
// Contract: abanto-gui-api v1.0.0
// Phase: Phase 1 — Foundation Contract (Original Design)
// Status: CONTRACT AUTHORED (ASUTRA-GUI implementation scheduled for Phase 6)

//! Original surface, compositor, input, and spatial-window contract for
//! `ASUTRA-GUI`.
//!
//! Independence guarantee: `abanto-gui-api` depends ONLY on `abanto-ipc-protocol`.
//! It has zero dependency on kernel internals or `ABANTO-OS` private memory.

#![no_std]

pub use abanto_ipc_protocol::{AbantoEndpointId, AbantoSharedWindow};

/// Major version of the ASUTRA-GUI wire protocol.
pub const ABANTO_GUI_API_MAJOR: u16 = 1;

/// Minor version of the ASUTRA-GUI wire protocol.
pub const ABANTO_GUI_API_MINOR: u16 = 0;

/// Opaque surface identifier assigned by the ASUTRA compositor.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AbantoSurfaceId(pub u64);

/// Pixel format descriptor for compositor buffer exchanges.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoPixelFormat {
    /// 32-bit little-endian blue-green-red-alpha.
    Bgra8888 = 1,
    /// 32-bit little-endian red-green-blue-alpha.
    Rgba8888 = 2,
    /// 30-bit color with 2-bit alpha (HDR-capable output).
    Rgb10A2 = 3,
}

/// Window presentation mode controlled by the ASUTRA window manager.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoWindowMode {
    /// Standard floating 2D window.
    Floating = 1,
    /// Tiled layout container.
    Tiled = 2,
    /// Full-output presentation mode.
    Fullscreen = 3,
    /// Spatial 3D panel positioned in compositor world coordinates.
    SpatialPanel = 4,
}

/// Descriptor used to request allocation or attachment of a render surface.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoSurfaceDesc {
    /// Assigned surface identifier (0 when requesting creation).
    pub surface_id: AbantoSurfaceId,
    /// Pixel width of the surface.
    pub width_px: u32,
    /// Pixel height of the surface.
    pub height_px: u32,
    /// Row stride in bytes.
    pub stride_bytes: u32,
    /// Pixel encoding (`AbantoPixelFormat`).
    pub pixel_format: u16,
    /// Window presentation mode (`AbantoWindowMode`).
    pub window_mode: u16,
    /// Shared-memory frame buffer carrying pixel data across IPC.
    pub frame_buffer: AbantoSharedWindow,
}

/// Normalized input event delivered from the OS input broker to a focused surface.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbantoInputEventKind {
    /// Keyboard scan or key state transition.
    KeyEvent = 1,
    /// Pointer movement in surface-local coordinates.
    PointerMove = 2,
    /// Pointer button press or release.
    PointerButton = 3,
    /// Multi-touch contact update.
    TouchContact = 4,
    /// Recognized higher-level gesture event.
    Gesture = 5,
    /// Focus gained or lost by this surface.
    FocusChange = 6,
}

/// Wire-stable input event record sent over IPC.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoInputEvent {
    /// Target surface identifier.
    pub surface_id: AbantoSurfaceId,
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Event classification (`AbantoInputEventKind`).
    pub kind: u16,
    /// Event modifier flags.
    pub modifiers: u16,
    /// Primary coordinate or key code.
    pub value_a: i32,
    /// Secondary coordinate or press/release state.
    pub value_b: i32,
    /// Tertiary parameter (e.g., touch contact ID or wheel delta).
    pub value_c: i32,
}

/// Minimal compositor spatial transform supporting both 2D and optional 3D panels.
///
/// Uses fixed-point 16.16 values so the wire contract remains FPU-independent
/// inside `#![no_std]` IPC paths.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoSpatialTransform {
    /// X translation in fixed-point 16.16 logical units.
    pub pos_x_q16: i32,
    /// Y translation in fixed-point 16.16 logical units.
    pub pos_y_q16: i32,
    /// Z depth offset in fixed-point 16.16 logical units.
    pub pos_z_q16: i32,
    /// Uniform opacity factor (`0` = transparent, `65535` = opaque).
    pub opacity_q16: u16,
    /// Compositor layer stack order.
    pub z_order: i16,
}

// Compile-time wire layout assertions.
const _: [(); 56] = [(); core::mem::size_of::<AbantoSurfaceDesc>()];
const _: [(); 8] = [(); core::mem::align_of::<AbantoSurfaceDesc>()];
const _: [(); 32] = [(); core::mem::size_of::<AbantoInputEvent>()];
const _: [(); 8] = [(); core::mem::align_of::<AbantoInputEvent>()];
const _: [(); 16] = [(); core::mem::size_of::<AbantoSpatialTransform>()];
const _: [(); 4] = [(); core::mem::align_of::<AbantoSpatialTransform>()];

