// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (Independent Core 03 — `asutra-gui.aui`)
// Environment: #![no_std], zero unsafe, zero alloc, zero FPU

//! Original **ASUTRA** frame composition planner (works identically on Mode 3
//! `OsAdapterBackend` and Mode 4 `DirectKernelBackend`).

use abanto_gui_api::AbantoSurfaceId;

use crate::surface::{SurfaceGraph, MAX_SURFACES};

/// Single ordered draw operation emitted by the ASUTRA compositor planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompositeLayer {
    /// Target surface to sample during scanout.
    pub surface_id: AbantoSurfaceId,
    /// Back-to-front stack order index.
    pub z_order: i16,
    /// Uniform opacity (`0..=65535`).
    pub opacity_q16: u16,
}

/// Complete back-to-front composition plan for a single output frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramePlan {
    /// Ordered layers ready for 2D/3D GPU or software scanout.
    pub layers: [Option<CompositeLayer>; MAX_SURFACES],
    /// Number of valid entries in `layers`.
    pub layer_count: usize,
    /// True when at least one visible surface changed since last present.
    pub needs_present: bool,
}

/// Builds a deterministic back-to-front [`FramePlan`] using zero heap allocation.
pub fn plan_frame(scene: &SurfaceGraph) -> FramePlan {
    let nodes = scene.nodes();
    let mut layers: [Option<CompositeLayer>; MAX_SURFACES] = [None; MAX_SURFACES];
    let mut count = 0usize;
    let mut needs_present = false;

    let mut i = 0usize;
    while i < MAX_SURFACES {
        let n = nodes[i];
        if n.active && n.visible && n.transform.opacity_q16 > 0 {
            if n.dirty {
                needs_present = true;
            }
            let entry = CompositeLayer {
                surface_id: n.desc.surface_id,
                z_order: n.transform.z_order,
                opacity_q16: n.transform.opacity_q16,
            };
            // Insertion sort by ascending z_order (back to front).
            let mut pos = count;
            while pos > 0 {
                if let Some(prev) = layers[pos - 1] {
                    if prev.z_order > entry.z_order {
                        layers[pos] = Some(prev);
                        pos -= 1;
                        continue;
                    }
                }
                break;
            }
            layers[pos] = Some(entry);
            count += 1;
        }
        i += 1;
    }

    FramePlan {
        layers,
        layer_count: count,
        needs_present,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_gui_api::{AbantoPixelFormat, AbantoSpatialTransform, AbantoSurfaceDesc, AbantoWindowMode};
    use abanto_ipc_protocol::{AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ};

    fn make_desc() -> AbantoSurfaceDesc {
        AbantoSurfaceDesc {
            surface_id: AbantoSurfaceId(0),
            width_px: 128,
            height_px: 128,
            stride_bytes: 512,
            pixel_format: AbantoPixelFormat::Rgba8888 as u16,
            window_mode: AbantoWindowMode::Floating as u16,
            frame_buffer: AbantoSharedWindow {
                region_handle: 2,
                byte_len: 65_536,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ,
                reserved: 0,
            },
        }
    }

    #[test]
    fn sorts_layers_back_to_front_and_tracks_damage() {
        let mut scene = SurfaceGraph::new();
        let top = scene
            .create_surface(
                make_desc(),
                AbantoSpatialTransform {
                    pos_x_q16: 0,
                    pos_y_q16: 0,
                    pos_z_q16: 10,
                    opacity_q16: 65_535,
                    z_order: 10,
                },
                4096,
            )
            .expect("top");
        let bg = scene
            .create_surface(
                make_desc(),
                AbantoSpatialTransform {
                    pos_x_q16: 0,
                    pos_y_q16: 0,
                    pos_z_q16: 0,
                    opacity_q16: 65_535,
                    z_order: -5,
                },
                4096,
            )
            .expect("bg");

        let plan = plan_frame(&scene);
        assert!(plan.needs_present);
        assert_eq!(plan.layer_count, 2);
        assert_eq!(plan.layers[0].expect("first").surface_id, bg);
        assert_eq!(plan.layers[1].expect("second").surface_id, top);

        scene.clear_dirty_flags();
        assert!(!plan_frame(&scene).needs_present);
    }
}
