// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-audio.adm` · ADM8 · Ring-3 Isolated Audio Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-audio.adm`** 48kHz stereo PCM ring buffer driver (**`AsutraAudioRing`**).

/// Canonical audio sample rate in Hz (`48 kHz`).
pub const AUDIO_SAMPLE_RATE_HZ: u32 = 48_000;

/// Stereo channel count (`Left`, `Right`).
pub const AUDIO_CHANNELS: usize = 2;

/// Fixed stereo frame capacity inside the zero-heap `AsutraAudioRing`.
pub const ASUTRA_AUDIO_RING_FRAMES: usize = 256;

/// One interleaved 16-bit stereo PCM sample frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcmStereoFrame {
    pub left: i16,
    pub right: i16,
}

impl PcmStereoFrame {
    pub const SILENCE: Self = Self { left: 0, right: 0 };
}

/// Zero-heap bounded **`AsutraAudioRing`** (`48kHz` stereo `i16` PCM playback ring).
#[derive(Clone, Copy, Debug)]
pub struct AsutraAudioRing {
    frames: [PcmStereoFrame; ASUTRA_AUDIO_RING_FRAMES],
    head: usize,
    tail: usize,
    count: usize,
    pub underrun_count: u64,
    pub overrun_count: u64,
}

impl Default for AsutraAudioRing {
    fn default() -> Self {
        Self::new()
    }
}

impl AsutraAudioRing {
    pub const fn new() -> Self {
        Self {
            frames: [PcmStereoFrame::SILENCE; ASUTRA_AUDIO_RING_FRAMES],
            head: 0,
            tail: 0,
            count: 0,
            underrun_count: 0,
            overrun_count: 0,
        }
    }

    /// Writes a batch of stereo PCM frames into the ring, returning frames accepted.
    pub fn push_frames(&mut self, src: &[PcmStereoFrame]) -> usize {
        let mut written = 0usize;
        while written < src.len() {
            if self.count == ASUTRA_AUDIO_RING_FRAMES {
                self.overrun_count = self.overrun_count.saturating_add(1);
                break;
            }
            self.frames[self.tail] = src[written];
            self.tail = (self.tail + 1) % ASUTRA_AUDIO_RING_FRAMES;
            self.count += 1;
            written += 1;
        }
        written
    }

    /// Drains stereo PCM frames to hardware output, zero-filling with silence on underrun.
    pub fn drain_frames(&mut self, dst: &mut [PcmStereoFrame]) -> usize {
        let mut read = 0usize;
        while read < dst.len() {
            if self.count == 0 {
                dst[read] = PcmStereoFrame::SILENCE;
                self.underrun_count = self.underrun_count.saturating_add(1);
            } else {
                dst[read] = self.frames[self.head];
                self.head = (self.head + 1) % ASUTRA_AUDIO_RING_FRAMES;
                self.count -= 1;
            }
            read += 1;
        }
        read
    }

    #[inline]
    pub const fn buffered_frames(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushes_and_drains_48khz_stereo_pcm_with_silence_on_underrun() {
        let mut ring = AsutraAudioRing::new();
        let src = [
            PcmStereoFrame { left: 1200, right: -1200 },
            PcmStereoFrame { left: 2400, right: -2400 },
        ];
        assert_eq!(ring.push_frames(&src), 2);
        let mut dst = [PcmStereoFrame::SILENCE; 3];
        assert_eq!(ring.drain_frames(&mut dst), 3);
        assert_eq!(dst[0], src[0]);
        assert_eq!(dst[1], src[1]);
        assert_eq!(dst[2], PcmStereoFrame::SILENCE);
        assert_eq!(ring.underrun_count, 1);
    }
}
