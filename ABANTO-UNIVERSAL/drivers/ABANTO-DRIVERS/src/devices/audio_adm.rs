// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-audio.adm` · ADM8 · Ring-3 Isolated Audio Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-audio.adm`** lock-free SPSC zero-copy PCM descriptor ring (**`AsutraAudioRing`**).
//!
//! Exchanges capability-checked [`AudioZeroCopyGrant`] windows (`FLAG_BORROWED`) over a
//! lock-free [`LockFreeSpscIndex`] so 48kHz stereo PCM DMA buffers traverse OS/GUI/Driver
//! boundaries with zero sample bounce-buffer copying.

use abanto_ipc_protocol::{
    AbantoSharedWindow, LockFreeSpscIndex, ABANTO_SHMEM_FLAG_READ,
};

/// Canonical audio sample rate in Hz (`48 kHz`).
pub const AUDIO_SAMPLE_RATE_HZ: u32 = 48_000;

/// Stereo channel count (`Left`, `Right`).
pub const AUDIO_CHANNELS: usize = 2;

/// Fixed lock-free SPSC descriptor capacity inside the zero-heap `AsutraAudioRing` (power of 2).
pub const ASUTRA_AUDIO_RING_FRAMES: usize = 64;

/// One interleaved 16-bit stereo PCM sample frame descriptor (format metadata).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcmStereoFrame {
    /// Left channel 16-bit signed PCM sample.
    pub left: i16,
    /// Right channel 16-bit signed PCM sample.
    pub right: i16,
}

impl PcmStereoFrame {
    /// Zero-amplitude silent stereo frame.
    pub const SILENCE: Self = Self { left: 0, right: 0 };
}

/// Capability-checked zero-copy PCM page-grant descriptor enqueued onto [`AsutraAudioRing`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioZeroCopyGrant {
    /// Borrowed shared-memory / DMA window holding interleaved PCM frames (`FLAG_BORROWED`).
    pub window: AbantoSharedWindow,
    /// Valid stereo frame count contained inside `window`.
    pub frame_count: u32,
    /// Playback sample rate in Hz (e.g., `48_000`).
    pub sample_rate_hz: u32,
    /// Monotonic audio period sequence identifier.
    pub sequence: u64,
}

impl AudioZeroCopyGrant {
    /// Returns an empty sentinel zero-copy audio grant slot.
    pub const fn empty() -> Self {
        Self {
            window: AbantoSharedWindow {
                region_handle: 0,
                byte_len: 0,
                offset: 0,
                access_flags: 0,
                reserved: 0,
            },
            frame_count: 0,
            sample_rate_hz: 0,
            sequence: 0,
        }
    }

    /// Validates `FLAG_BORROWED`, read permission, non-zero frame count, and page alignment.
    pub const fn validate_zero_copy(&self, granule_bytes: u64) -> bool {
        if self.frame_count == 0
            || self.sample_rate_hz == 0
            || !self.window.is_borrowed()
            || (self.window.access_flags & ABANTO_SHMEM_FLAG_READ) == 0
        {
            return false;
        }
        let needed_bytes = (self.frame_count as u64).saturating_mul(4);
        if needed_bytes > self.window.byte_len {
            return false;
        }
        self.window.validate_for_granule(granule_bytes).is_ok()
    }
}

/// Zero-heap lock-free SPSC shared **`AsutraAudioRing`** exchanging borrowed PCM page grants.
#[derive(Debug)]
pub struct AsutraAudioRing {
    slots: [AudioZeroCopyGrant; ASUTRA_AUDIO_RING_FRAMES],
    spsc: LockFreeSpscIndex,
    /// Total hardware underrun periods observed while no DMA grant was queued.
    pub underrun_count: u64,
    /// Total ring overrun submissions rejected while the SPSC ring was full.
    pub overrun_count: u64,
}

impl Default for AsutraAudioRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraAudioRing {
    /// Creates an empty zero-copy lock-free SPSC 48kHz audio descriptor ring.
    pub const fn new() -> Self {
        Self {
            slots: [AudioZeroCopyGrant::empty(); ASUTRA_AUDIO_RING_FRAMES],
            spsc: LockFreeSpscIndex::new(ASUTRA_AUDIO_RING_FRAMES),
            underrun_count: 0,
            overrun_count: 0,
        }
    }

    /// Enqueues a capability-checked zero-copy [`FLAG_BORROWED`] audio buffer grant
    /// via lock-free SPSC `Acquire`/`Release` ordering with zero sample copying.
    pub fn enqueue_zero_copy_grant(&mut self, grant: AudioZeroCopyGrant, granule_bytes: u64) -> bool {
        if !grant.validate_zero_copy(granule_bytes) {
            return false;
        }
        let Some((slot_idx, next_tail)) = self.spsc.try_acquire_write_slot() else {
            self.overrun_count = self.overrun_count.saturating_add(1);
            return false;
        };
        self.slots[slot_idx] = grant;
        let _ = self.spsc.commit_write(next_tail);
        true
    }

    /// Dequeues the oldest pending zero-copy audio buffer grant for DMA scanout,
    /// recording an underrun when empty (zero silence memcpy).
    pub fn dequeue_zero_copy_grant(&mut self) -> Option<AudioZeroCopyGrant> {
        let Some((slot_idx, next_head)) = self.spsc.try_acquire_read_slot() else {
            self.underrun_count = self.underrun_count.saturating_add(1);
            return None;
        };
        let grant = self.slots[slot_idx];
        self.spsc.commit_read(next_head);
        Some(grant)
    }

    /// Returns the number of queued zero-copy PCM descriptors currently awaiting DMA.
    #[inline]
    pub fn buffered_frames(&self) -> usize {
        self.spsc.len()
    }

    /// Returns the cumulative count of lock-free SPSC doorbell kicks emitted by producers.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.spsc.doorbell_kicks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_ipc_protocol::FLAG_BORROWED;

    #[test]
    fn exchanges_flag_borrowed_pcm_windows_over_lock_free_spsc_without_memcpy() {
        let mut ring = AsutraAudioRing::new();
        let grant = AudioZeroCopyGrant {
            window: AbantoSharedWindow {
                region_handle: 44,
                byte_len: 4096,
                offset: 0,
                access_flags: ABANTO_SHMEM_FLAG_READ | FLAG_BORROWED,
                reserved: 0,
            },
            frame_count: 1024,
            sample_rate_hz: AUDIO_SAMPLE_RATE_HZ,
            sequence: 1,
        };
        assert!(ring.enqueue_zero_copy_grant(grant, 4096));
        assert_eq!(ring.buffered_frames(), 1);
        assert_eq!(ring.doorbell_kicks(), 1);
        assert_eq!(ring.dequeue_zero_copy_grant(), Some(grant));
        assert_eq!(ring.dequeue_zero_copy_grant(), None);
        assert_eq!(ring.underrun_count, 1);

        // Non-borrowed descriptor must be rejected cleanly.
        let mut non_borrowed = grant;
        non_borrowed.window.access_flags = ABANTO_SHMEM_FLAG_READ;
        assert!(!ring.enqueue_zero_copy_grant(non_borrowed, 4096));
    }
}
