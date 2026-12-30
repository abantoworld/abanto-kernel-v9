// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (`asutra-gui.aui` · AUI8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc, zero FPU

//! **Abanto Package & Module Manager (`apm`)** GUI state, **`> RUN APP`** launcher,
//! and live **`.aep`** app compositor binder.
//!
//! Strictly OS-independent: consumes ONLY `abanto-gui-api` and `abanto-ipc-protocol`
//! so both Mode 3 (`OsAdapterBackend`) and Mode 4 (`DirectKernelBackend`) link cleanly.

use abanto_gui_api::{
    AbantoSpatialTransform, AbantoSurfaceDesc, AbantoSurfaceId, AbantoWindowMode,
};

use crate::asbc::{AsbcChannel, AsbcDrawItem, AsbcFrame, GlassMaterial};
use crate::compositor::{plan_frame, FramePlan};
use crate::surface::{SurfaceError, SurfaceGraph};

/// Canonical UI prompt label for launching an isolated `.aep` application.
pub const RUN_APP_LABEL: &str = "> RUN APP";

/// Maximum installed `.aep` package entries rendered in the `apm` UI drawer.
pub const MAX_APM_UI_ITEMS: usize = 16;

/// Maximum simultaneous live `.aep` application surfaces tracked by the compositor.
pub const MAX_LIVE_AEP_APPS: usize = 16;

/// Errors emitted by the `apm` GUI launcher and live `.aep` compositor bridge.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppLaunchError {
    /// Selected package slot is not installed.
    PackageNotFound = 1,
    /// Package name did not end with `.aep` extension.
    NotAnAepPackage = 2,
    /// Maximum concurrent live `.aep` app count reached.
    LiveTableFull = 3,
    /// Underlying ASUTRA surface graph rejected the app surface.
    Surface(SurfaceError),
}

/// One package/module row displayed in the **Abanto Package & Module Manager (`apm`)** glass UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApmUiEntry {
    /// Stable package slot identifier.
    pub slot_id: u32,
    /// Short ASCII name buffer (e.g., `"notes.aep"`).
    pub name: [u8; 24],
    /// Valid byte length inside `name`.
    pub name_len: usize,
    /// True when the package is runnable via `> RUN APP`.
    pub runnable_aep: bool,
    /// True when a live instance is currently composited.
    pub running: bool,
}

impl ApmUiEntry {
    const fn empty() -> Self {
        Self {
            slot_id: 0,
            name: [0u8; 24],
            name_len: 0,
            runnable_aep: false,
            running: false,
        }
    }

    /// Returns the valid package name slice.
    #[inline]
    pub fn name_bytes(&self) -> &[u8] {
        &self.name[..self.name_len]
    }
}

/// Structured command emitted when the user activates **`> RUN APP`**.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AepLaunchRequest {
    /// Target `apm` package slot identifier.
    pub slot_id: u32,
    /// Compositor surface assigned to the live `.aep` app.
    pub surface_id: AbantoSurfaceId,
}

/// Live `.aep` application surface bound inside the ASUTRA compositor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveAepApp {
    /// Owning package slot identifier.
    pub slot_id: u32,
    /// Bound ASUTRA compositor surface.
    pub surface_id: AbantoSurfaceId,
    /// True when the entry is active.
    pub active: bool,
}

impl LiveAepApp {
    const fn empty() -> Self {
        Self {
            slot_id: 0,
            surface_id: AbantoSurfaceId(0),
            active: false,
        }
    }
}

/// Integrated `apm` panel controller, `> RUN APP` launcher, and live `.aep` compositor.
#[derive(Debug)]
pub struct ApmGuiCompositor {
    entries: [ApmUiEntry; MAX_APM_UI_ITEMS],
    entry_count: usize,
    live_apps: [LiveAepApp; MAX_LIVE_AEP_APPS],
    /// Underlying zero-FPU spatial surface graph.
    pub scene: SurfaceGraph,
    /// Lock-free ASBC glass UI synchronization channel.
    pub asbc: AsbcChannel,
}

impl Default for ApmGuiCompositor {
    fn default() -> Self {
        Self::new()
    }
}

impl ApmGuiCompositor {
    /// Initializes an empty `apm` glass UI and live `.aep` compositor.
    pub const fn new() -> Self {
        Self {
            entries: [ApmUiEntry::empty(); MAX_APM_UI_ITEMS],
            entry_count: 0,
            live_apps: [LiveAepApp::empty(); MAX_LIVE_AEP_APPS],
            scene: SurfaceGraph::new(),
            asbc: AsbcChannel::new(),
        }
    }

    /// Registers a package/module entry in the `apm` glass manager list.
    pub fn add_package_entry(&mut self, slot_id: u32, raw_name: &[u8]) -> Result<(), AppLaunchError> {
        if self.entry_count >= MAX_APM_UI_ITEMS {
            return Err(AppLaunchError::LiveTableFull);
        }
        let copy_len = raw_name.len().min(24);
        let mut name = [0u8; 24];
        name[..copy_len].copy_from_slice(&raw_name[..copy_len]);
        let runnable_aep = name[..copy_len].ends_with(b".aep");

        self.entries[self.entry_count] = ApmUiEntry {
            slot_id,
            name,
            name_len: copy_len,
            runnable_aep,
            running: false,
        };
        self.entry_count += 1;
        Ok(())
    }

    /// Handles the **`> RUN APP`** trigger: validates `.aep`, attaches a live compositor
    /// surface, marks the `apm` row running, and publishes a fresh lock-free ASBC frame.
    pub fn run_app(
        &mut self,
        slot_id: u32,
        mut surface_desc: AbantoSurfaceDesc,
        granule_bytes: u64,
    ) -> Result<AepLaunchRequest, AppLaunchError> {
        let mut entry_idx = None;
        let mut i = 0usize;
        while i < self.entry_count {
            if self.entries[i].slot_id == slot_id {
                entry_idx = Some(i);
                break;
            }
            i += 1;
        }
        let idx = entry_idx.ok_or(AppLaunchError::PackageNotFound)?;
        if !self.entries[idx].runnable_aep {
            return Err(AppLaunchError::NotAnAepPackage);
        }

        let mut live_idx = None;
        let mut j = 0usize;
        while j < MAX_LIVE_AEP_APPS {
            if !self.live_apps[j].active {
                live_idx = Some(j);
                break;
            }
            j += 1;
        }
        let lidx = live_idx.ok_or(AppLaunchError::LiveTableFull)?;

        surface_desc.window_mode = AbantoWindowMode::Floating as u16;
        let xf = AbantoSpatialTransform {
            pos_x_q16: 64 << 16,
            pos_y_q16: 64 << 16,
            pos_z_q16: (lidx as i32) << 16,
            opacity_q16: u16::MAX,
            z_order: lidx as i16,
        };
        let surface_id = self
            .scene
            .create_surface(surface_desc, xf, granule_bytes)
            .map_err(AppLaunchError::Surface)?;

        self.live_apps[lidx] = LiveAepApp {
            slot_id,
            surface_id,
            active: true,
        };
        self.entries[idx].running = true;
        let _ = self.asbc.publish_slot(lidx % crate::asbc::ASBC_SLOTS);
        Ok(AepLaunchRequest { slot_id, surface_id })
    }

    /// Builds an ASBC glass UI snapshot containing every live `.aep` app window.
    pub fn build_asbc_glass_frame(&self, sequence: u64) -> AsbcFrame {
        let mut frame = AsbcFrame::empty();
        frame.sequence = sequence;
        let mut i = 0usize;
        while i < MAX_LIVE_AEP_APPS {
            let app = self.live_apps[i];
            if app.active {
                let _ = frame.push(AsbcDrawItem {
                    surface_id: app.surface_id,
                    x_px: 48 + (i as i32) * 24,
                    y_px: 48 + (i as i32) * 24,
                    width_px: 800,
                    height_px: 520,
                    material: GlassMaterial::dark_glass(),
                    z_order: i as i16,
                    active: true,
                });
            }
            i += 1;
        }
        frame
    }

    /// Plans the back-to-front live `.aep` composition frame.
    pub fn compose_live(&self) -> FramePlan {
        plan_frame(&self.scene)
    }

    /// Detaches and cleans up a closed or crashed live `.aep` app without harming the GUI.
    pub fn close_app(&mut self, surface_id: AbantoSurfaceId) -> Result<(), AppLaunchError> {
        let _ = self
            .scene
            .destroy_surface(surface_id)
            .map_err(AppLaunchError::Surface)?;
        let mut i = 0usize;
        while i < MAX_LIVE_AEP_APPS {
            if self.live_apps[i].active && self.live_apps[i].surface_id == surface_id {
                let slot_id = self.live_apps[i].slot_id;
                self.live_apps[i].active = false;
                let mut k = 0usize;
                while k < self.entry_count {
                    if self.entries[k].slot_id == slot_id {
                        self.entries[k].running = false;
                        break;
                    }
                    k += 1;
                }
                return Ok(());
            }
            i += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_gui_api::AbantoPixelFormat;
    use abanto_ipc_protocol::{AbantoSharedWindow, ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_WRITE};

    fn sample_surface() -> AbantoSurfaceDesc {
        AbantoSurfaceDesc {
            surface_id: AbantoSurfaceId(0),
            width_px: 800,
            height_px: 520,
            stride_bytes: 800 * 4,
            pixel_format: AbantoPixelFormat::Bgra8888 as u16,
            window_mode: AbantoWindowMode::Floating as u16,
            frame_buffer: AbantoSharedWindow {
                region_handle: 5,
                byte_len: 1_667_072,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE,
                reserved: 0,
            },
        }
    }

    #[test]
    fn launches_live_aep_app_via_run_app_and_builds_glass_asbc_frame() {
        let mut gui = ApmGuiCompositor::new();
        assert_eq!(RUN_APP_LABEL, "> RUN APP");
        assert!(gui.add_package_entry(1, b"demo.aep").is_ok());
        assert!(gui.add_package_entry(2, b"driver.adm").is_ok());

        // Non-.aep artifacts cannot launch via > RUN APP.
        assert_eq!(
            gui.run_app(2, sample_surface(), 4096),
            Err(AppLaunchError::NotAnAepPackage)
        );

        let req = gui.run_app(1, sample_surface(), 4096).expect("launched");
        assert_eq!(gui.compose_live().layer_count, 1);
        assert_eq!(gui.build_asbc_glass_frame(1).item_count, 1);
        assert!(gui.asbc.acquire_latest().is_some());
        assert!(gui.close_app(req.surface_id).is_ok());
        assert_eq!(gui.compose_live().layer_count, 0);
    }
}
