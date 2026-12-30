// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-input.adm` · ADM8 · Ring-3 Isolated Input Router)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-input.adm`** unified input router aggregating
//! Keyboard, Mouse, and Touch events from `abanto-usb.adm` and platform HID sources.

use abanto_ipc_protocol::LockFreeSpscIndex;

use crate::devices::usb_xhci_adm::{AsutraInputRing, UsbHidEvent, UsbHidKind};

/// Maximum unified events held inside [`UnifiedInputRouter`].
pub const UNIFIED_INPUT_CAP: usize = 64;

/// Unified input packet delivered to `asutra-gui.aui` or headless CLI consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnifiedInputEvent {
    /// Originating HID device class (`Keyboard`, `Mouse`, or `Touch`).
    pub source_kind: UsbHidKind,
    /// `true` on key/button/contact press, `false` on release.
    pub pressed: bool,
    /// Normalized scan code or button/finger identifier.
    pub code: u16,
    /// Relative pointer delta X or absolute touch X coordinate.
    pub x: i16,
    /// Relative pointer delta Y or absolute touch Y coordinate.
    pub y: i16,
    /// Monotonic event capture timestamp in nanoseconds.
    pub timestamp_ns: u64,
}

impl UnifiedInputEvent {
    /// Returns a zeroed default input event slot.
    pub const fn empty() -> Self {
        Self {
            source_kind: UsbHidKind::Keyboard,
            pressed: false,
            code: 0,
            x: 0,
            y: 0,
            timestamp_ns: 0,
        }
    }
}

/// Zero-heap lock-free SPSC unified input aggregator for Keyboard, Mouse, and Touch streams.
#[derive(Debug)]
pub struct UnifiedInputRouter {
    queue: [UnifiedInputEvent; UNIFIED_INPUT_CAP],
    spsc: LockFreeSpscIndex,
    /// Cumulative keyboard events routed.
    pub key_events: u64,
    /// Cumulative mouse/pointer events routed.
    pub pointer_events: u64,
    /// Cumulative touch contact events routed.
    pub touch_events: u64,
}

impl Default for UnifiedInputRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl UnifiedInputRouter {
    /// Creates an empty zero-heap lock-free SPSC unified input router.
    pub const fn new() -> Self {
        Self {
            queue: [UnifiedInputEvent::empty(); UNIFIED_INPUT_CAP],
            spsc: LockFreeSpscIndex::new(UNIFIED_INPUT_CAP),
            key_events: 0,
            pointer_events: 0,
            touch_events: 0,
        }
    }

    /// Drains ready HID events from `abanto-usb.adm`'s [`AsutraInputRing`] into the unified SPSC queue.
    pub fn ingest_usb_ring(&mut self, ring: &mut AsutraInputRing) -> usize {
        let mut ingested = 0usize;
        while self.spsc.len() < UNIFIED_INPUT_CAP {
            let ev = match ring.pop() {
                Some(e) => e,
                None => break,
            };
            if self.push_hid(ev) {
                ingested += 1;
            }
        }
        ingested
    }

    /// Enqueues a single normalized HID event via lock-free SPSC and updates per-class counters.
    pub fn push_hid(&mut self, ev: UsbHidEvent) -> bool {
        let Some((slot_idx, next_tail)) = self.spsc.try_acquire_write_slot() else {
            return false;
        };
        match ev.kind {
            UsbHidKind::Keyboard => self.key_events = self.key_events.saturating_add(1),
            UsbHidKind::Mouse => self.pointer_events = self.pointer_events.saturating_add(1),
            UsbHidKind::Touch => self.touch_events = self.touch_events.saturating_add(1),
        }
        self.queue[slot_idx] = UnifiedInputEvent {
            source_kind: ev.kind,
            pressed: ev.pressed,
            code: ev.code,
            x: ev.axis_x,
            y: ev.axis_y,
            timestamp_ns: ev.timestamp_ns,
        };
        let _ = self.spsc.commit_write(next_tail);
        true
    }

    /// Pops the next ordered unified input event for the active consumer via lock-free SPSC.
    pub fn next_event(&mut self) -> Option<UnifiedInputEvent> {
        let Some((slot_idx, next_head)) = self.spsc.try_acquire_read_slot() else {
            return None;
        };
        let ev = self.queue[slot_idx];
        self.spsc.commit_read(next_head);
        Some(ev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_keyboard_mouse_and_touch_events_from_usb_ring() {
        let mut usb = AsutraInputRing::new();
        assert!(usb.push(UsbHidEvent {
            kind: UsbHidKind::Keyboard,
            port_id: 1,
            pressed: true,
            code: 0x1C,
            axis_x: 0,
            axis_y: 0,
            timestamp_ns: 1,
        }));
        assert!(usb.push(UsbHidEvent {
            kind: UsbHidKind::Touch,
            port_id: 2,
            pressed: true,
            code: 1,
            axis_x: 320,
            axis_y: 240,
            timestamp_ns: 2,
        }));

        let mut router = UnifiedInputRouter::new();
        assert_eq!(router.ingest_usb_ring(&mut usb), 2);
        assert_eq!(router.key_events, 1);
        assert_eq!(router.touch_events, 1);
        assert_eq!(router.next_event().expect("k").source_kind, UsbHidKind::Keyboard);
        assert_eq!(router.next_event().expect("t").source_kind, UsbHidKind::Touch);
    }
}
