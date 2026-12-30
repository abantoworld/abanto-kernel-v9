// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Crate: abanto-gui-sdk
// Environment: #![no_std]
// Independence: Depends ONLY on abanto-gui-api & abanto-core-sdk (zero kernel internals).
// Status: AUTHORED (ASUTRA compositor runtime is Phase 6 — NOT IMPLEMENTED)

//! ASUTRA-GUI `#![no_std]` application SDK.
//!
//! Provides surface descriptor builders, FPU-free fixed-point 16.16 spatial
//! transform helpers, bounded software framebuffer drawing routines, and
//! normalized input event helpers over versioned `abanto-gui-api` messages.

#![no_std]

pub use abanto_core_sdk::{
    AbantoCapToken, AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError, AbantoIpcKind, AbantoSharedWindow,
    AbantoTransport, EnvelopeBuilder,
};
pub use abanto_gui_api::{
    AbantoInputEvent, AbantoInputEventKind, AbantoPixelFormat, AbantoSpatialTransform, AbantoSurfaceDesc,
    AbantoSurfaceId, AbantoWindowMode, ABANTO_GUI_API_MAJOR, ABANTO_GUI_API_MINOR,
};

/// IPC opcode to request surface creation from the ASUTRA compositor.
pub const ABANTO_GUI_OPCODE_CREATE_SURFACE: u32 = 0x3001;

/// IPC opcode to commit a rendered frame buffer to the ASUTRA compositor.
pub const ABANTO_GUI_OPCODE_COMMIT_SURFACE: u32 = 0x3002;

/// IPC opcode to apply a spatial transform update to an existing surface.
pub const ABANTO_GUI_OPCODE_SET_TRANSFORM: u32 = 0x3003;

/// Packed 32-bit RGBA color value for software surface rendering.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbantoColorRgba(pub u32);

impl AbantoColorRgba {
    /// Constructs a color from 8-bit channels (`r, g, b, a`).
    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(((a as u32) << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32))
    }

    /// Encodes the color into 4 little-endian bytes for `Bgra8888` buffers.
    #[inline]
    pub const fn to_bgra_bytes(self) -> [u8; 4] {
        let r = (self.0 & 0xFF) as u8;
        let g = ((self.0 >> 8) & 0xFF) as u8;
        let b = ((self.0 >> 16) & 0xFF) as u8;
        let a = ((self.0 >> 24) & 0xFF) as u8;
        [b, g, r, a]
    }
}

/// Converts a signed integer coordinate into fixed-point 16.16 format.
#[inline]
pub const fn to_q16(value: i32) -> i32 {
    value << 16
}

/// Creates a validated [`AbantoSurfaceDesc`] for an IPC shared-memory buffer.
pub const fn build_surface_desc(
    width_px: u32,
    height_px: u32,
    pixel_format: AbantoPixelFormat,
    window_mode: AbantoWindowMode,
    frame_buffer: AbantoSharedWindow,
) -> Result<AbantoSurfaceDesc, AbantoIpcError> {
    if width_px == 0 || height_px == 0 {
        return Err(AbantoIpcError::InvalidMemoryWindow);
    }
    let stride_bytes = width_px.saturating_mul(4);
    let required = (stride_bytes as u64).saturating_mul(height_px as u64);
    if frame_buffer.byte_len < required {
        return Err(AbantoIpcError::InvalidMemoryWindow);
    }
    match frame_buffer.validate() {
        Ok(()) => Ok(AbantoSurfaceDesc {
            surface_id: AbantoSurfaceId(0),
            width_px,
            height_px,
            stride_bytes,
            pixel_format: pixel_format as u16,
            window_mode: window_mode as u16,
            frame_buffer,
        }),
        Err(err) => Err(err),
    }
}

/// Builds an identity fixed-point spatial transform positioned at `(x, y, z)`.
#[inline]
pub const fn spatial_transform_at(x: i32, y: i32, z: i32, z_order: i16, opacity: u16) -> AbantoSpatialTransform {
    AbantoSpatialTransform {
        pos_x_q16: to_q16(x),
        pos_y_q16: to_q16(y),
        pos_z_q16: to_q16(z),
        opacity_q16: opacity,
        z_order,
    }
}

/// Fills a bounded rectangle inside a caller-owned `Bgra8888` pixel buffer.
#[allow(clippy::too_many_arguments)]
pub fn fill_rect_bgra(
    pixels: &mut [u8],
    surface_width: u32,
    surface_height: u32,
    x: u32,
    y: u32,
    rect_w: u32,
    rect_h: u32,
    color: AbantoColorRgba,
) {
    let encoded = color.to_bgra_bytes();
    let max_x = x.saturating_add(rect_w).min(surface_width);
    let max_y = y.saturating_add(rect_h).min(surface_height);
    let stride = (surface_width as usize).saturating_mul(4);

    let mut row = y;
    while row < max_y {
        let mut col = x;
        while col < max_x {
            let offset = (row as usize).saturating_mul(stride).saturating_add((col as usize) * 4);
            if offset + 4 <= pixels.len() {
                pixels[offset..offset + 4].copy_from_slice(&encoded);
            }
            col += 1;
        }
        row += 1;
    }
}

/// Encodes a surface-commit request envelope destined for the ASUTRA compositor.
pub fn build_commit_msg(
    sender: AbantoEndpointId,
    compositor: AbantoEndpointId,
    auth: AbantoCapToken,
    surface_id: AbantoSurfaceId,
    sequence: u64,
) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
    let mut payload = [0u8; 16];
    payload[0..8].copy_from_slice(&surface_id.0.to_le_bytes());
    payload[8..16].copy_from_slice(&sequence.to_le_bytes());

    EnvelopeBuilder::new(AbantoIpcKind::Request, sender, compositor, ABANTO_GUI_OPCODE_COMMIT_SURFACE)
        .auth(auth)
        .payload(&payload)?
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_surface_buffer_bounds() {
        let too_small = AbantoSharedWindow {
            region_handle: 1,
            byte_len: 4096,
            offset: 0,
            access_flags: 0b11,
            reserved: 0,
        };
        assert_eq!(
            build_surface_desc(64, 64, AbantoPixelFormat::Bgra8888, AbantoWindowMode::Floating, too_small),
            Err(AbantoIpcError::InvalidMemoryWindow)
        );

        let exact = AbantoSharedWindow {
            region_handle: 1,
            byte_len: 16384,
            offset: 0,
            access_flags: 0b11,
            reserved: 0,
        };
        let desc = build_surface_desc(64, 64, AbantoPixelFormat::Bgra8888, AbantoWindowMode::Floating, exact)
            .expect("exact 64x64x4 buffer fits");
        assert_eq!(desc.stride_bytes, 256);
    }

    #[test]
    fn fill_rect_writes_expected_bgra_pixels() {
        let mut buf = [0u8; 16];
        fill_rect_bgra(&mut buf, 2, 2, 0, 0, 1, 1, AbantoColorRgba::new(0x11, 0x22, 0x33, 0xFF));
        assert_eq!(&buf[0..4], &[0x33, 0x22, 0x11, 0xFF]);
        assert_eq!(&buf[4..8], &[0x00, 0x00, 0x00, 0x00]);
    }
}
