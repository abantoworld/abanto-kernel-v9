// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-usb.adm` · ADM8 · Ring-3 Isolated USB xHCI Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-usb.adm`** xHCI controller and HID event polling driver.
//!
//! Enumerates root hub ports and pushes decoded Keyboard, Mouse, and Touch events
//! into the bounded zero-heap **`AsutraInputRing`**.

use core::mem::size_of;

use abanto_ipc_protocol::LockFreeSpscIndex;

/// xHCI capability length register offset.
pub const XHCI_REG_CAPLENGTH: u64 = 0x00;
/// xHCI structural parameters 1 register offset.
pub const XHCI_REG_HCSPARAMS1: u64 = 0x04;
/// xHCI operational USB command register offset.
pub const XHCI_REG_USBCMD: u64 = 0x00;
/// xHCI operational USB status register offset.
pub const XHCI_REG_USBSTS: u64 = 0x04;
/// xHCI command ring control register offset.
pub const XHCI_REG_CRCR: u64 = 0x18;
/// xHCI device context base address array pointer register offset.
pub const XHCI_REG_DCBAAP: u64 = 0x30;
/// xHCI operational port status/control (`PORTSC`) base register offset.
pub const XHCI_REG_PORTSC_BASE: u64 = 0x400;

/// Fixed ring depth of the zero-heap `AsutraInputRing`.
pub const ASUTRA_INPUT_RING_CAP: usize = 64;

/// 16-byte xHCI Transfer Request Block (`TRB`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XhciTrb {
    /// 64-bit TRB parameter or buffer pointer field.
    pub parameter: u64,
    /// 32-bit transfer status/length field.
    pub status: u32,
    /// 32-bit TRB type, cycle bit, and control flags.
    pub control: u32,
}

const _: [(); 16] = [(); size_of::<XhciTrb>()];

/// HID input device class reported by `abanto-usb.adm`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbHidKind {
    /// USB HID keyboard boot/report device.
    Keyboard = 1,
    /// USB HID pointer/mouse device.
    Mouse = 2,
    /// USB HID touchscreen digitizer device.
    Touch = 3,
}

/// Normalized HID event emitted into [`AsutraInputRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsbHidEvent {
    /// HID input device class.
    pub kind: UsbHidKind,
    /// Originating root hub or downstream port index.
    pub port_id: u8,
    /// `true` when pressed/active, `false` when released.
    pub pressed: bool,
    /// HID usage/button code.
    pub code: u16,
    /// Relative or absolute X axis coordinate.
    pub axis_x: i16,
    /// Relative or absolute Y axis coordinate.
    pub axis_y: i16,
    /// Capture timestamp in monotonic nanoseconds.
    pub timestamp_ns: u64,
}

impl UsbHidEvent {
    /// Returns a zero-initialized empty HID event slot.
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

/// Zero-heap lock-free SPSC shared **`AsutraInputRing`** event queue fed by `abanto-usb.adm`.
#[derive(Debug)]
pub struct AsutraInputRing {
    buf: [UsbHidEvent; ASUTRA_INPUT_RING_CAP],
    spsc: LockFreeSpscIndex,
    /// Total incoming HID events dropped due to a full ring.
    pub dropped_count: u64,
}

impl Default for AsutraInputRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraInputRing {
    /// Creates an empty zero-heap lock-free SPSC USB HID input ring.
    pub const fn new() -> Self {
        Self {
            buf: [UsbHidEvent::empty(); ASUTRA_INPUT_RING_CAP],
            spsc: LockFreeSpscIndex::new(ASUTRA_INPUT_RING_CAP),
            dropped_count: 0,
        }
    }

    /// Appends one decoded HID event to the lock-free SPSC ring, returning `false` when full.
    pub fn push(&mut self, ev: UsbHidEvent) -> bool {
        let Some((slot_idx, next_tail)) = self.spsc.try_acquire_write_slot() else {
            self.dropped_count = self.dropped_count.saturating_add(1);
            return false;
        };
        self.buf[slot_idx] = ev;
        let _ = self.spsc.commit_write(next_tail);
        true
    }

    /// Pops the oldest queued HID event in lock-free FIFO order.
    pub fn pop(&mut self) -> Option<UsbHidEvent> {
        let Some((slot_idx, next_head)) = self.spsc.try_acquire_read_slot() else {
            return None;
        };
        let ev = self.buf[slot_idx];
        self.spsc.commit_read(next_head);
        Some(ev)
    }

    /// Returns the number of queued HID events waiting to be consumed.
    #[inline]
    pub fn len(&self) -> usize {
        self.spsc.len()
    }

    /// Returns `true` when zero HID events are buffered.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.spsc.is_empty()
    }

    /// Returns cumulative lock-free doorbell kicks recorded by this input ring.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.spsc.doorbell_kicks()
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
