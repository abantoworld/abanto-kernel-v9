// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: asutra-gui (`asutra-gui.aui` · AUI8 · Ring-3)
// Environment: #![no_std], zero unsafe, zero alloc, zero FPU

//! Lock-free **`ASBC`** (ASUTRA Scene Buffer Channel) glass UI command pipeline.
//!
//! Uses atomic acquire/release sequence numbers over fixed static triple-buffer
//! slots (`ASBC_SLOTS = 3`) so UI producers and the compositor scanout loop exchange
//! glass layers without locks, heap allocation, or kernel-internal coupling.

use core::sync::atomic::{AtomicU64, Ordering};

use abanto_gui_api::AbantoSurfaceId;

/// 4-byte protocol magic identifying an ASBC glass scene frame ("ASBC").
pub const ASBC_MAGIC: u32 = 0x4153_4243;

/// Number of static lock-free frame slots (triple buffering).
pub const ASBC_SLOTS: usize = 3;

/// Maximum glass UI draw primitives carried per single ASBC frame snapshot.
pub const MAX_ASBC_ITEMS: usize = 32;

/// Fixed-point glass material descriptor (FPU-free `#![no_std]`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlassMaterial {
    /// Background tint color encoded as ARGB8888.
    pub tint_argb: u32,
    /// Translucency opacity in `0..=65535` (Q16).
    pub opacity_q16: u16,
    /// Blur strength radius in logical pixels.
    pub blur_radius_px: u8,
    /// Border highlight intensity (`0..=255`).
    pub edge_highlight: u8,
}

impl GlassMaterial {
    /// Default subtle dark-glass panel styling.
    pub const fn dark_glass() -> Self {
        Self {
            tint_argb: 0xB8_0F_17_2A,
            opacity_q16: 54_000,
            blur_radius_px: 12,
            edge_highlight: 96,
        }
    }
}

/// One glass UI primitive published inside an ASBC snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsbcDrawItem {
    /// Owning compositor surface identifier.
    pub surface_id: AbantoSurfaceId,
    /// Screen-space X coordinate (logical pixels).
    pub x_px: i32,
    /// Screen-space Y coordinate (logical pixels).
    pub y_px: i32,
    /// Width in logical pixels.
    pub width_px: u32,
    /// Height in logical pixels.
    pub height_px: u32,
    /// Glass material parameters.
    pub material: GlassMaterial,
    /// Z-order stack index (higher draws on top).
    pub z_order: i16,
    /// Active item flag.
    pub active: bool,
}

impl AsbcDrawItem {
    const fn empty() -> Self {
        Self {
            surface_id: AbantoSurfaceId(0),
            x_px: 0,
            y_px: 0,
            width_px: 0,
            height_px: 0,
            material: GlassMaterial::dark_glass(),
            z_order: 0,
            active: false,
        }
    }
}

/// Complete immutable glass frame snapshot published over ASBC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsbcFrame {
    /// Must equal `ASBC_MAGIC` ("ASBC").
    pub magic: u32,
    /// Monotonic frame sequence number.
    pub sequence: u64,
    /// Number of valid items stored in `items`.
    pub item_count: usize,
    /// Fixed array of glass UI primitives.
    pub items: [AsbcDrawItem; MAX_ASBC_ITEMS],
}

impl AsbcFrame {
    /// Creates an empty ASBC frame with the canonical magic tag.
    pub const fn empty() -> Self {
        Self {
            magic: ASBC_MAGIC,
            sequence: 0,
            item_count: 0,
            items: [AsbcDrawItem::empty(); MAX_ASBC_ITEMS],
        }
    }

    /// Appends a glass primitive if capacity remains.
    pub fn push(&mut self, item: AsbcDrawItem) -> bool {
        if self.item_count >= MAX_ASBC_ITEMS {
            return false;
        }
        self.items[self.item_count] = item;
        self.item_count += 1;
        true
    }
}

/// Lock-free ASBC publication tracker coordinating triple-buffer slot handoff.
#[derive(Debug)]
pub struct AsbcChannel {
    /// Packed published index (low 2 bits) and monotonic sequence counter (bits 2..).
    published_state: AtomicU64,
    /// Sequence last consumed by the scanout thread.
    last_presented_seq: AtomicU64,
}

impl Default for AsbcChannel {
    fn default() -> Self {
        Self::new()
    }
}

impl AsbcChannel {
    /// Initializes a lock-free ASBC channel with zero published frames.
    pub const fn new() -> Self {
        Self {
            published_state: AtomicU64::new(0),
            last_presented_seq: AtomicU64::new(0),
        }
    }

    /// Publishes `slot_index` (`0..ASBC_SLOTS`) atomically with Release ordering.
    ///
    /// Returns the newly assigned monotonic frame sequence number.
    pub fn publish_slot(&self, slot_index: usize) -> Option<u64> {
        if slot_index >= ASBC_SLOTS {
            return None;
        }
        let prev = self.published_state.load(Ordering::Relaxed);
        let next_seq = (prev >> 2).saturating_add(1);
        let packed = (next_seq << 2) | (slot_index as u64);
        self.published_state.store(packed, Ordering::Release);
        Some(next_seq)
    }

    /// Acquires the latest unpublished `(slot_index, sequence)` pair, or `None` if idle.
    pub fn acquire_latest(&self) -> Option<(usize, u64)> {
        let packed = self.published_state.load(Ordering::Acquire);
        let seq = packed >> 2;
        if seq == 0 {
            return None;
        }
        let seen = self.last_presented_seq.load(Ordering::Relaxed);
        if seq <= seen {
            return None;
        }
        self.last_presented_seq.store(seq, Ordering::Release);
        Some(((packed & 0b11) as usize, seq))
    }

    /// Returns the last sequence number presented by the scanout loop.
    #[inline]
    pub fn last_presented(&self) -> u64 {
        self.last_presented_seq.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_and_acquires_glass_frames_without_locks() {
        let chan = AsbcChannel::new();
        assert_eq!(chan.acquire_latest(), None);
        assert_eq!(chan.publish_slot(1), Some(1));
        assert_eq!(chan.acquire_latest(), Some((1, 1)));
        assert_eq!(chan.acquire_latest(), None);
        assert_eq!(chan.publish_slot(2), Some(2));
        assert_eq!(chan.publish_slot(0), Some(3));
        assert_eq!(chan.acquire_latest(), Some((0, 3)));
        assert_eq!(chan.last_presented(), 3);
    }
}
