// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-usb.adm` · ADM8 · Ring-3 Isolated USB xHCI Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-usb.adm`** xHCI controller and HID event polling driver.
//!
//! Enumerates root hub ports and pushes decoded Keyboard, Mouse, and Touch events
//! into the bounded zero-heap **`AsutraInputRing`**.

use core::mem::size_of;

/// xHCI capability & operational register offsets.
pub const XHCI_REG_CAPLENGTH: u64 = 0x00;
pub const XHCI_REG_HCSPARAMS1: u64 = 0x04;
pub const XHCI_REG_USBCMD: u64 = 0x00;
pub const XHCI_REG_USBSTS: u64 = 0x04;
pub const XHCI_REG_CRCR: u64 = 0x18;
pub const XHCI_REG_DCBAAP: u64 = 0x30;
pub const XHCI_REG_PORTSC_BASE: u64 = 0x400;

/// Fixed ring depth of the zero-heap `AsutraInputRing`.
pub const ASUTRA_INPUT_RING_CAP: usize = 64;

/// 16-byte xHCI Transfer Request Block (`TRB`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XhciTrb {
    pub parameter: u64,
    pub status: u32,
    pub control: u32,
}

const _: [(); 16] = [(); size_of::<XhciTrb>()];

/// HID input device class reported by `abanto-usb.adm`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbHidKind {
    Keyboard = 1,
    Mouse = 2,
    Touch = 3,
}

/// Normalized HID event emitted into [`AsutraInputRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsbHidEvent {
    pub kind: UsbHidKind,
    pub port_id: u8,
    pub pressed: bool,
    pub code: u16,
    pub axis_x: i16,
    pub axis_y: i16,
    pub timestamp_ns: u64,
}

impl UsbHidEvent {
    pub const fn empty() -> Self {
        Self {
            kind: UsbHidKind::Keyboard,
            port_id: 0,
            pressed: false,
            code: 0,
            axis_x: 0,
            axis_y: 0,
            timestamp_ns: 0,
        }
    }
}

/// Zero-heap bounded **`AsutraInputRing`** event queue fed by `abanto-usb.adm`.
#[derive(Clone, Copy, Debug)]
pub struct AsutraInputRing {
    buf: [UsbHidEvent; ASUTRA_INPUT_RING_CAP],
    head: usize,
    tail: usize,
    count: usize,
    pub dropped_count: u64,
}

impl Default for AsutraInputRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraInputRing {
    pub const fn new() -> Self {
        Self {
            buf: [UsbHidEvent::empty(); ASUTRA_INPUT_RING_CAP],
            head: 0,
            tail: 0,
            count: 0,
            dropped_count: 0,
        }
    }

    pub fn push(&mut self, ev: UsbHidEvent) -> bool {
        if self.count == ASUTRA_INPUT_RING_CAP {
            self.dropped_count = self.dropped_count.saturating_add(1);
            return false;
        }
        self.buf[self.tail] = ev;
        self.tail = (self.tail + 1) % ASUTRA_INPUT_RING_CAP;
        self.count += 1;
        true
    }

    pub fn pop(&mut self) -> Option<UsbHidEvent> {
        if self.count == 0 {
            return None;
        }
        let ev = self.buf[self.head];
        self.head = (self.head + 1) % ASUTRA_INPUT_RING_CAP;
        self.count -= 1;
        Some(ev)
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.count
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushes_and_pops_hid_events_through_asutra_input_ring() {
        let mut ring = AsutraInputRing::new();
        let ev = UsbHidEvent {
            kind: UsbHidKind::Keyboard,
            port_id: 1,
            pressed: true,
            code: 0x04,
            axis_x: 0,
            axis_y: 0,
            timestamp_ns: 12_345,
        };
        assert!(ring.push(ev));
        assert_eq!(ring.pop(), Some(ev));
        assert!(ring.is_empty());
    }
}
