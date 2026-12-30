// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 Kernel Core — Early Diagnostic Ring)
// Environment: #![no_std], zero unsafe, zero alloc

//! Fixed-size `#![no_std]` recovery diagnostic ring buffer for early boot logs.
//!
//! Works before any filesystem, OS service, or GUI exists, and mirrors bytes
//! cleanly to any [`ConsoleHal`] backend.

use abanto_kernel_abi::AbantoKernelError;

use crate::hal::ConsoleHal;

/// Capacity of the static Ring-0 recovery log buffer (bytes).
pub const DIAG_RING_BYTES: usize = 2048;

/// Zero-heap ring buffer storing recent kernel diagnostic output.
#[derive(Clone, Copy, Debug)]
pub struct DiagRing {
    buf: [u8; DIAG_RING_BYTES],
    write_pos: usize,
    total_written: u64,
}

impl Default for DiagRing {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagRing {
    /// Creates an empty diagnostic ring buffer.
    pub const fn new() -> Self {
        Self {
            buf: [0u8; DIAG_RING_BYTES],
            write_pos: 0,
            total_written: 0,
        }
    }

    /// Appends a bounded byte slice into the ring, overwriting oldest bytes if full.
    pub fn write(&mut self, bytes: &[u8]) -> usize {
        let mut i = 0usize;
        while i < bytes.len() {
            self.buf[self.write_pos] = bytes[i];
            self.write_pos = (self.write_pos + 1) % DIAG_RING_BYTES;
            self.total_written = self.total_written.saturating_add(1);
            i += 1;
        }
        bytes.len()
    }

    /// Total bytes emitted into the ring since boot.
    #[inline]
    pub const fn total_written(&self) -> u64 {
        self.total_written
    }

    /// Current valid unread length retained inside the ring.
    #[inline]
    pub fn retained_len(&self) -> usize {
        if self.total_written >= (DIAG_RING_BYTES as u64) {
            DIAG_RING_BYTES
        } else {
            self.total_written as usize
        }
    }

    /// Flushes retained bytes in chronological order into `console`.
    pub fn flush_to(&self, console: &mut impl ConsoleHal) -> Result<usize, AbantoKernelError> {
        let len = self.retained_len();
        if len == 0 {
            return Ok(0);
        }
        if self.total_written < (DIAG_RING_BYTES as u64) {
            console.write_bytes(&self.buf[..len])
        } else {
            let first = console.write_bytes(&self.buf[self.write_pos..])?;
            let second = console.write_bytes(&self.buf[..self.write_pos])?;
            Ok(first + second)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestConsole {
        out: [u8; 64],
        len: usize,
    }

    impl ConsoleHal for TestConsole {
        fn write_bytes(&mut self, data: &[u8]) -> Result<usize, AbantoKernelError> {
            let copy_len = data.len().min(self.out.len().saturating_sub(self.len));
            self.out[self.len..self.len + copy_len].copy_from_slice(&data[..copy_len]);
            self.len += copy_len;
            Ok(copy_len)
        }
    }

    #[test]
    fn writes_and_flushes_chronologically() {
        let mut ring = DiagRing::new();
        assert_eq!(ring.write(b"AK9 "), 4);
        assert_eq!(ring.write(b"OK"), 2);
        let mut con = TestConsole {
            out: [0u8; 64],
            len: 0,
        };
        assert_eq!(ring.flush_to(&mut con), Ok(6));
        assert_eq!(&con.out[..6], b"AK9 OK");
    }
}
