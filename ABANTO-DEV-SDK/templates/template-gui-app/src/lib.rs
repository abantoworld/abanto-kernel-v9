// SPDX-License-Identifier: Apache-2.0 OR MIT
// Template: template-gui-app (ASUTRA-GUI #![no_std] Application)

#![no_std]

use abanto_gui_sdk::{
    fill_rect_bgra, spatial_transform_at, AbantoColorRgba, AbantoSpatialTransform,
};

/// Returns the initial spatial placement for your ASUTRA window surface.
pub const fn initial_transform() -> AbantoSpatialTransform {
    spatial_transform_at(32, 32, 0, 1, u16::MAX)
}

/// Paints a solid background frame into a `Bgra8888` pixel buffer.
pub fn paint_frame(pixels: &mut [u8], width_px: u32, height_px: u32) {
    fill_rect_bgra(
        pixels,
        width_px,
        height_px,
        0,
        0,
        width_px,
        height_px,
        AbantoColorRgba::new(241, 245, 249, 255),
    );
}
