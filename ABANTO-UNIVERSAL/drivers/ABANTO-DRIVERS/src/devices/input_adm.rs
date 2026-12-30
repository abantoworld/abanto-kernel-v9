// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-input.adm` · ADM8 · Ring-3 Isolated Input Router)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-input.adm`** unified input router aggregating
//! Keyboard, Mouse, and Touch events from `abanto-usb.adm` and platform HID sources.

use crate::devices::usb_xhci_adm::{AsutraInputRing, UsbHidEvent, UsbHidKind};

/// Maximum unified events held inside [`UnifiedInputRouter`].
pub const UNIFIED_INPUT_CAP: usize = 64;

/// Unified input packet delivered to `asutra-gui.aui` or headless CLI consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnifiedInputEvent {
    pub source_kind: UsbHidKind,
    pub pressed: bool,
    pub code: u16,
    pub x: i16,
    pub y: i16,
    pub timestamp_ns: u64,
}

impl UnifiedInputEvent {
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

/// Zero-heap unified input aggregator for Keyboard, Mouse, and Touch streams.
#[derive(Clone, Copy, Debug)]
pub struct UnifiedInputRouter {
    queue: [UnifiedInputEvent; UNIFIED_INPUT_CAP],
    head: usize,
    tail: usize,
    count: usize,
    pub key_events: u64,
    pub pointer_events: u64,
    pub touch_events: u64,
}

impl Default for UnifiedInputRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl UnifiedInputRouter {
    pub const fn new() -> Self {
        Self {
            queue: [UnifiedInputEvent::empty(); UNIFIED_INPUT_CAP],
            head: 0,
            tail: 0,
            count: 0,
            key_events: 0,
            pointer_events: 0,
            touch_events: 0,
        }
    }

    /// Drains ready HID events from `abanto-usb.adm`'s [`AsutraInputRing`] into the unified queue.
    pub fn ingest_usb_ring(&mut self, ring: &mut AsutraInputRing) -> usize {
        let mut ingested = 0usize;
        while self.count < UNIFIED_INPUT_CAP {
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

    /// Enqueues a single normalized HID event and updates per-class counters.
    pub fn push_hid(&mut self, ev: UsbHidEvent) -> bool {
        if self.count == UNIFIED_INPUT_CAP {
            return false;
        }
        match ev.kind {
            UsbHidKind::Keyboard => self.key_events = self.key_events.saturating_add(1),
            UsbHidKind::Mouse => self.pointer_events = self.pointer_events.saturating_add(1),
            UsbHidKind::Touch => self.touch_events = self.touch_events.saturating_add(1),
        }
        self.queue[self.tail] = UnifiedInputEvent {
            source_kind: ev.kind,
            pressed: ev.pressed,
            code: ev.code,
            x: ev.axis_x,
            y: ev.axis_y,
            timestamp_ns: ev.timestamp_ns,
        };
        self.tail = (self.tail + 1) % UNIFIED_INPUT_CAP;
        self.count += 1;
        true
    }

    /// Pops the next ordered unified input event for the active consumer.
    pub fn next_event(&mut self) -> Option<UnifiedInputEvent> {
        if self.count == 0 {
            return None;
        }
        let ev = self.queue[self.head];
        self.head = (self.head + 1) % UNIFIED_INPUT_CAP;
        self.count -= 1;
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
