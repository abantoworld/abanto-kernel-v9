// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (Independent Core 03 — `asutra-gui.aui`)
// Environment: #![no_std], zero unsafe, zero alloc, zero FPU

//! Original **ASUTRA** spatial surface graph and window-state table.
//!
//! Uses fixed-point 16.16 `AbantoSpatialTransform` so 2D floating, tiled, fullscreen,
//! and 3D spatial panels share one single `#![no_std]` scene representation without
//! requiring floating-point units or any external display server protocol.

use abanto_gui_api::{
    AbantoPixelFormat, AbantoSpatialTransform, AbantoSurfaceDesc, AbantoSurfaceId, AbantoWindowMode,
};
use abanto_ipc_protocol::{AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ};

/// Maximum concurrent surfaces retained inside the static ASUTRA scene table.
pub const MAX_SURFACES: usize = 32;

/// Errors returned by the ASUTRA surface graph manager.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceError {
    /// Width, height, or stride was invalid for the declared pixel format.
    InvalidGeometry = 1,
    /// Shared-memory buffer failed granule/flag validation.
    InvalidBuffer = 2,
    /// Surface scene table has reached capacity.
    SceneFull = 3,
    /// Requested surface identifier was not found.
    SurfaceNotFound = 4,
}

/// Complete tracked compositor node inside ASUTRA-GUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceNode {
    /// Surface geometry and backing shared buffer descriptor.
    pub desc: AbantoSurfaceDesc,
    /// Fixed-point 16.16 spatial transform and Z-order stack index.
    pub transform: AbantoSpatialTransform,
    /// True when the surface is visible during frame composition.
    pub visible: bool,
    /// True when pixels changed since the previous presented frame.
    pub dirty: bool,
    /// Active slot flag.
    pub active: bool,
}

impl SurfaceNode {
    const fn empty() -> Self {
        Self {
            desc: AbantoSurfaceDesc {
                surface_id: AbantoSurfaceId(0),
                width_px: 0,
                height_px: 0,
                stride_bytes: 0,
                pixel_format: AbantoPixelFormat::Bgra8888 as u16,
                window_mode: AbantoWindowMode::Floating as u16,
                frame_buffer: AbantoSharedWindow {
                    region_handle: 0,
                    byte_len: 0,
                    offset: 0,
                    access_flags: 0,
                    reserved: 0,
                },
            },
            transform: AbantoSpatialTransform {
                pos_x_q16: 0,
                pos_y_q16: 0,
                pos_z_q16: 0,
                opacity_q16: u16::MAX,
                z_order: 0,
            },
            visible: false,
            dirty: false,
            active: false,
        }
    }
}

/// Static, zero-heap ASUTRA spatial scene graph.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceGraph {
    nodes: [SurfaceNode; MAX_SURFACES],
    next_id: u64,
    focused: Option<AbantoSurfaceId>,
}

impl Default for SurfaceGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfaceGraph {
    /// Creates an empty ASUTRA scene graph.
    pub const fn new() -> Self {
        Self {
            nodes: [SurfaceNode::empty(); MAX_SURFACES],
            next_id: 1,
            focused: None,
        }
    }

    /// Registers a new surface with validated geometry and backing shared window.
    pub fn create_surface(
        &mut self,
        mut desc: AbantoSurfaceDesc,
        transform: AbantoSpatialTransform,
        granule_bytes: u64,
    ) -> Result<AbantoSurfaceId, SurfaceError> {
        if desc.width_px == 0 || desc.height_px == 0 {
            return Err(SurfaceError::InvalidGeometry);
        }
        let min_stride = desc
            .width_px
            .checked_mul(4)
            .ok_or(SurfaceError::InvalidGeometry)?;
        if desc.stride_bytes < min_stride {
            return Err(SurfaceError::InvalidGeometry);
        }
        desc.frame_buffer
            .validate_for_granule(granule_bytes)
            .map_err(|_| SurfaceError::InvalidBuffer)?;
        if (desc.frame_buffer.access_flags & ABANTO_SHMEM_FLAG_READ) == 0 {
            return Err(SurfaceError::InvalidBuffer);
        }

        let mut slot = None;
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if !self.nodes[i].active {
                slot = Some(i);
                break;
            }
            i += 1;
        }
        let idx = slot.ok_or(SurfaceError::SceneFull)?;
        let id = AbantoSurfaceId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        desc.surface_id = id;
        self.nodes[idx] = SurfaceNode {
            desc,
            transform,
            visible: true,
            dirty: true,
            active: true,
        };
        if self.focused.is_none() {
            self.focused = Some(id);
        }
        Ok(id)
    }

    /// Updates spatial transform (2D position, 3D depth, opacity, Z-order) and marks dirty.
    pub fn update_transform(
        &mut self,
        id: AbantoSurfaceId,
        transform: AbantoSpatialTransform,
    ) -> Result<(), SurfaceError> {
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.nodes[i].active && self.nodes[i].desc.surface_id == id {
                self.nodes[i].transform = transform;
                self.nodes[i].dirty = true;
                return Ok(());
            }
            i += 1;
        }
        Err(SurfaceError::SurfaceNotFound)
    }

    /// Returns the currently focused surface identifier.
    #[inline]
    pub const fn focused(&self) -> Option<AbantoSurfaceId> {
        self.focused
    }

    /// Changes focus to an active visible surface.
    pub fn set_focus(&mut self, id: AbantoSurfaceId) -> Result<(), SurfaceError> {
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.nodes[i].active && self.nodes[i].desc.surface_id == id {
                self.focused = Some(id);
                return Ok(());
            }
            i += 1;
        }
        Err(SurfaceError::SurfaceNotFound)
    }

    /// Destroys a surface and clears focus if it was focused.
    pub fn destroy_surface(&mut self, id: AbantoSurfaceId) -> Result<(), SurfaceError> {
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.nodes[i].active && self.nodes[i].desc.surface_id == id {
                self.nodes[i].active = false;
                self.nodes[i].visible = false;
                self.nodes[i].dirty = false;
                if self.focused == Some(id) {
                    self.focused = None;
                }
                return Ok(());
            }
            i += 1;
        }
        Err(SurfaceError::SurfaceNotFound)
    }

    /// Returns a slice-friendly copy of all nodes for the compositor planner.
    #[inline]
    pub const fn nodes(&self) -> &[SurfaceNode; MAX_SURFACES] {
        &self.nodes
    }

    /// Marks every dirty surface as presented after frame scanout.
    pub fn clear_dirty_flags(&mut self) {
        let mut i = 0usize;
        while i < MAX_SURFACES {
            if self.nodes[i].active {
                self.nodes[i].dirty = false;
            }
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_ipc_protocol::ABANTO_SHMEM_FLAG_WRITE;

    #[test]
    fn creates_transforms_and_tracks_focus_without_os_dependency() {
        let mut scene = SurfaceGraph::new();
        let desc = AbantoSurfaceDesc {
            surface_id: AbantoSurfaceId(0),
            width_px: 640,
            height_px: 480,
            stride_bytes: 640 * 4,
            pixel_format: AbantoPixelFormat::Bgra8888 as u16,
            window_mode: AbantoWindowMode::SpatialPanel as u16,
            frame_buffer: AbantoSharedWindow {
                region_handle: 1,
                byte_len: 1_228_800,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
        };
        let xf = AbantoSpatialTransform {
            pos_x_q16: 100 << 16,
            pos_y_q16: 50 << 16,
            pos_z_q16: 0,
            opacity_q16: u16::MAX,
            z_order: 1,
        };
        let id = scene.create_surface(desc, xf, 4096).expect("surface ok");
        assert_eq!(scene.focused(), Some(id));
        assert_eq!(scene.destroy_surface(id), Ok(()));
        assert_eq!(scene.focused(), None);
    }
}
