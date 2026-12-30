// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-gpu.adm` · ADM8 · Ring-3 Isolated GPU Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-gpu.adm`** GOP/Framebuffer and VirtIO-GPU 2D command driver.
//!
//! Feeds **`AsutraCommandRing`** for GPU-native rendering and display scanout without
//! coupling Ring-0 or OS services to graphics hardware.

use core::mem::size_of;

use abanto_ipc_protocol::LockFreeSpscIndex;

/// Bounded command queue depth inside `AsutraCommandRing`.
pub const ASUTRA_CMD_RING_CAP: usize = 64;

/// VirtIO-GPU 2D control command identifiers.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtioGpuCmdType {
    /// Query active display geometry (`VIRTIO_GPU_CMD_GET_DISPLAY_INFO`).
    GetDisplayInfo = 0x0100,
    /// Allocate a 2D host resource (`VIRTIO_GPU_CMD_RESOURCE_CREATE_2D`).
    ResourceCreate2d = 0x0101,
    /// Bind a resource to a scanout output (`VIRTIO_GPU_CMD_SET_SCANOUT`).
    SetScanout = 0x0103,
    /// Flush a damaged rectangle to screen (`VIRTIO_GPU_CMD_RESOURCE_FLUSH`).
    ResourceFlush = 0x0104,
    /// Transfer guest pixel rectangle to host (`VIRTIO_GPU_CMD_TRANSFER_TO_HOST_2D`).
    TransferToHost2d = 0x0105,
}

/// 24-byte VirtIO-GPU control header (`virtio_gpu_ctrl_hdr`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtioGpuCtrlHdr {
    /// Command opcode matching [`VirtioGpuCmdType`].
    pub cmd_type: u32,
    /// Control flags (e.g. fence request bit).
    pub flags: u32,
    /// Asynchronous completion fence identifier.
    pub fence_id: u64,
    /// Virgl 3D context identifier (`0` for 2D scanout).
    pub ctx_id: u32,
    /// Reserved alignment padding.
    pub padding: u32,
}

const _: [(); 24] = [(); size_of::<VirtioGpuCtrlHdr>()];

/// GOP / Linear Framebuffer scanout geometry descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GopScanoutInfo {
    /// Physical base address of the granted linear framebuffer.
    pub fb_phys_base: u64,
    /// Visible horizontal resolution in pixels.
    pub width: u32,
    /// Visible vertical resolution in pixels.
    pub height: u32,
    /// Scanline stride in pixels.
    pub stride_pixels: u32,
    /// Packed bytes per pixel (typically `4` for BGRA8888/RGBA8888).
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
    /// Serialized VirtIO-GPU 24-byte header.
    pub hdr: VirtioGpuCtrlHdr,
    /// Target GPU resource identifier.
    pub resource_id: u32,
    /// Damage rectangle X origin in pixels.
    pub x: u32,
    /// Damage rectangle Y origin in pixels.
    pub y: u32,
    /// Damage rectangle width in pixels.
    pub w: u32,
    /// Damage rectangle height in pixels.
    pub h: u32,
}

impl GpuDrawCommand {
    /// Returns a zero-initialized empty draw command slot.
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

/// Zero-heap lock-free SPSC shared **`AsutraCommandRing`** for GPU / GDI scanout submission.
#[derive(Debug)]
pub struct AsutraCommandRing {
    cmds: [GpuDrawCommand; ASUTRA_CMD_RING_CAP],
    spsc: LockFreeSpscIndex,
}

impl Default for AsutraCommandRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraCommandRing {
    /// Creates an empty zero-heap lock-free SPSC GPU command submission ring.
    pub const fn new() -> Self {
        Self {
            cmds: [GpuDrawCommand::empty(); ASUTRA_CMD_RING_CAP],
            spsc: LockFreeSpscIndex::new(ASUTRA_CMD_RING_CAP),
        }
    }

    /// Appends one draw command to the lock-free SPSC ring, returning `false` when full.
    pub fn submit(&mut self, cmd: GpuDrawCommand) -> bool {
        let Some((slot_idx, next_tail)) = self.spsc.try_acquire_write_slot() else {
            return false;
        };
        self.cmds[slot_idx] = cmd;
        let _ = self.spsc.commit_write(next_tail);
        true
    }

    /// Pops the oldest pending GPU draw command in lock-free FIFO order.
    pub fn drain_next(&mut self) -> Option<GpuDrawCommand> {
        let (slot_idx, next_head) = self.spsc.try_acquire_read_slot()?;
        let c = self.cmds[slot_idx];
        self.spsc.commit_read(next_head);
        Some(c)
    }

    /// Returns the number of queued GPU commands currently awaiting execution.
    #[inline]
    pub fn len(&self) -> usize {
        self.spsc.len()
    }

    /// Returns `true` when zero GPU commands are currently awaiting execution.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.spsc.is_empty()
    }

    /// Returns cumulative fastpath doorbell kicks recorded on this command ring.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.spsc.doorbell_kicks()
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
