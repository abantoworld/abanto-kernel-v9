// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-gpu.adm` · ADM8 · Ring-3 Isolated GPU Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-gpu.adm`** GOP/Framebuffer and VirtIO-GPU 2D command driver.
//!
//! Feeds **`AsutraCommandRing`** for GPU-native rendering and display scanout without
//! coupling Ring-0 or OS services to graphics hardware.

use core::mem::size_of;

/// Bounded command queue depth inside `AsutraCommandRing`.
pub const ASUTRA_CMD_RING_CAP: usize = 64;

/// VirtIO-GPU 2D control command identifiers.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtioGpuCmdType {
    GetDisplayInfo = 0x0100,
    ResourceCreate2d = 0x0101,
    SetScanout = 0x0103,
    ResourceFlush = 0x0104,
    TransferToHost2d = 0x0105,
}

/// 24-byte VirtIO-GPU control header (`virtio_gpu_ctrl_hdr`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtioGpuCtrlHdr {
    pub cmd_type: u32,
    pub flags: u32,
    pub fence_id: u64,
    pub ctx_id: u32,
    pub padding: u32,
}

const _: [(); 24] = [(); size_of::<VirtioGpuCtrlHdr>()];

/// GOP / Linear Framebuffer scanout geometry descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GopScanoutInfo {
    pub fb_phys_base: u64,
    pub width: u32,
    pub height: u32,
    pub stride_pixels: u32,
    pub bytes_per_pixel: u8,
}

impl GopScanoutInfo {
    /// Computes exact byte offset for pixel `(x, y)` with strict bounds checking.
    pub const fn pixel_byte_offset(&self, x: u32, y: u32) -> Option<u64> {
        if x >= self.width || y >= self.height || self.bytes_per_pixel == 0 {
            return None;
        }
        let idx = (y as u64).saturating_mul(self.stride_pixels as u64).saturating_add(x as u64);
        Some(idx.saturating_mul(self.bytes_per_pixel as u64))
    }
}

/// Bounded command entry pushed onto [`AsutraCommandRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuDrawCommand {
    pub hdr: VirtioGpuCtrlHdr,
    pub resource_id: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl GpuDrawCommand {
    pub const fn empty() -> Self {
        Self {
            hdr: VirtioGpuCtrlHdr {
                cmd_type: 0,
                flags: 0,
                fence_id: 0,
                ctx_id: 0,
                padding: 0,
            },
            resource_id: 0,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        }
    }
}

/// Zero-heap bounded **`AsutraCommandRing`** for GPU / GDI scanout submission.
#[derive(Clone, Copy, Debug)]
pub struct AsutraCommandRing {
    cmds: [GpuDrawCommand; ASUTRA_CMD_RING_CAP],
    head: usize,
    tail: usize,
    count: usize,
}

impl Default for AsutraCommandRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraCommandRing {
    pub const fn new() -> Self {
        Self {
            cmds: [GpuDrawCommand::empty(); ASUTRA_CMD_RING_CAP],
            head: 0,
            tail: 0,
            count: 0,
        }
    }

    pub fn submit(&mut self, cmd: GpuDrawCommand) -> bool {
        if self.count == ASUTRA_CMD_RING_CAP {
            return false;
        }
        self.cmds[self.tail] = cmd;
        self.tail = (self.tail + 1) % ASUTRA_CMD_RING_CAP;
        self.count += 1;
        true
    }

    pub fn drain_next(&mut self) -> Option<GpuDrawCommand> {
        if self.count == 0 {
            return None;
        }
        let c = self.cmds[self.head];
        self.head = (self.head + 1) % ASUTRA_CMD_RING_CAP;
        self.count -= 1;
        Some(c)
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_gop_scanout_and_virtio_gpu_command_ring() {
        let gop = GopScanoutInfo {
            fb_phys_base: 0xFD00_0000,
            width: 1280,
            height: 720,
            stride_pixels: 1280,
            bytes_per_pixel: 4,
        };
        assert_eq!(gop.pixel_byte_offset(10, 2), Some((2 * 1280 + 10) * 4));
        assert_eq!(gop.pixel_byte_offset(1280, 0), None);

        let mut ring = AsutraCommandRing::new();
        let cmd = GpuDrawCommand {
            hdr: VirtioGpuCtrlHdr {
                cmd_type: VirtioGpuCmdType::ResourceFlush as u32,
                flags: 0,
                fence_id: 1,
                ctx_id: 0,
                padding: 0,
            },
            resource_id: 1,
            x: 0,
            y: 0,
            w: 1280,
            h: 720,
        };
        assert!(ring.submit(cmd));
        assert_eq!(ring.drain_next(), Some(cmd));
    }
}
