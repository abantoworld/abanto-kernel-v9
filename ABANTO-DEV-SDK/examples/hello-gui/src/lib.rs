// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Example: hello-gui (ASUTRA-GUI #![no_std] Application)
// Dependencies: auk-core-sdk & auk-gui-sdk ONLY (zero kernel internals)
// Status: AUTHORED (Live window rendering pending Phase 6 ASUTRA compositor)

//! Minimal `#![no_std]` ASUTRA-GUI example that creates a surface descriptor,
//! renders a slate backdrop with a cobalt card into a caller-supplied BGRA buffer,
//! tracks click counts from [`AukInputEvent`], and emits a commit IPC message.

#![no_std]

use auk_gui_sdk::{
    build_commit_msg, build_surface_desc, fill_rect_bgra, spatial_transform_at, AukCapToken,
    AukColorRgba, AukEndpointId, AukInputEvent, AukInputEventKind, AukIpcError, AukPixelFormat,
    AukSharedWindow, AukSpatialTransform, AukSurfaceDesc, AukSurfaceId, AukTransport,
    AukWindowMode,
};

/// Default sample surface width in pixels.
pub const SAMPLE_WIDTH_PX: u32 = 160;
/// Default sample surface height in pixels.
pub const SAMPLE_HEIGHT_PX: u32 = 120;

/// Minimal stateful GUI window model.
#[derive(Clone, Copy, Debug)]
pub struct HelloGuiWindow {
    /// Compositor-assigned surface identifier.
    pub surface_id: AukSurfaceId,
    /// Monotonic frame commit counter.
    pub frame_seq: u64,
    /// Number of pointer press events received by this window.
    pub click_count: u32,
}

impl HelloGuiWindow {
    /// Creates a new unbound window handle.
    pub const fn new(surface_id: AukSurfaceId) -> Self {
        Self {
            surface_id,
            frame_seq: 0,
            click_count: 0,
        }
    }

    /// Constructs the initial floating surface descriptor over a shared-memory window.
    pub const fn surface_desc(&self, buffer: AukSharedWindow) -> Result<AukSurfaceDesc, AukIpcError> {
        build_surface_desc(
            SAMPLE_WIDTH_PX,
            SAMPLE_HEIGHT_PX,
            AukPixelFormat::Bgra8888,
            AukWindowMode::Floating,
            buffer,
        )
    }

    /// Returns the window's initial fixed-point spatial transform.
    pub const fn initial_transform(&self) -> AukSpatialTransform {
        spatial_transform_at(64, 48, 0, 1, u16::MAX)
    }

    /// Renders a clean frame into the caller-provided `Bgra8888` pixel slice.
    pub fn render(&mut self, pixels: &mut [u8]) {
        let bg = AukColorRgba::new(15, 23, 42, 255);
        let accent = if (self.click_count % 2) == 0 {
            AukColorRgba::new(29, 78, 216, 255)
        } else {
            AukColorRgba::new(5, 150, 105, 255)
        };
        let panel = AukColorRgba::new(248, 250, 252, 255);

        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 0, 0, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, bg);
        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 16, 16, 128, 88, panel);
        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 32, 32, 96, 24, accent);
    }

    /// Processes a single normalized compositor input event.
    pub fn on_input(&mut self, event: &AukInputEvent) {
        if event.kind == (AukInputEventKind::PointerButton as u16) && event.value_b == 1 {
            self.click_count = self.click_count.saturating_add(1);
        }
    }

    /// Advances the frame counter and transmits a commit envelope to the compositor.
    pub fn commit<T: AukTransport>(
        &mut self,
        self_ep: AukEndpointId,
        compositor_ep: AukEndpointId,
        auth: AukCapToken,
        transport: &mut T,
    ) -> Result<(), AukIpcError> {
        self.frame_seq = self.frame_seq.saturating_add(1);
        let msg = build_commit_msg(self_ep, compositor_ep, auth, self.surface_id, self.frame_seq)?;
        transport.send(&msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use auk_core_sdk::{AukIpcEnvelope, AukKernelError};

    struct DummyCompositor {
        commits: usize,
    }

    impl AukTransport for DummyCompositor {
        fn send(&mut self, envelope: &AukIpcEnvelope) -> Result<(), AukIpcError> {
            envelope.header.validate()?;
            self.commits += 1;
            Ok(())
        }
        fn receive(&mut self, _ep: AukEndpointId) -> Result<AukIpcEnvelope, AukIpcError> {
            Err(AukIpcError::QueueFull)
        }
        fn diag_write(&mut self, m: &[u8]) -> Result<usize, AukKernelError> {
            Ok(m.len())
        }
    }

    #[test]
    fn gui_window_renders_and_commits() {
        let mut pixels = [0u8; (SAMPLE_WIDTH_PX * SAMPLE_HEIGHT_PX * 4) as usize];
        let mut win = HelloGuiWindow::new(AukSurfaceId(7));
        let mut tx = DummyCompositor { commits: 0 };

        win.render(&mut pixels);
        assert_eq!(&pixels[0..4], &[42, 23, 15, 255]);

        let click = AukInputEvent {
            surface_id: AukSurfaceId(7),
            timestamp_ns: 1000,
            kind: AukInputEventKind::PointerButton as u16,
            modifiers: 0,
            value_a: 40,
            value_b: 1,
            value_c: 0,
        };
        win.on_input(&click);
        assert_eq!(win.click_count, 1);

        win.commit(AukEndpointId(50), AukEndpointId(3), AukCapToken(9), &mut tx)
            .expect("commit succeeds");
        assert_eq!(tx.commits, 1);
    }
}
