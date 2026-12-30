// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Example: hello-gui (ASUTRA-GUI #![no_std] Application)
// Dependencies: abanto-core-sdk & abanto-gui-sdk ONLY (zero kernel internals)
// Status: AUTHORED (Live window rendering pending Phase 6 ASUTRA compositor)

//! Minimal `#![no_std]` ASUTRA-GUI example that creates a surface descriptor,
//! renders a slate backdrop with a cobalt card into a caller-supplied BGRA buffer,
//! tracks click counts from [`AbantoInputEvent`], and emits a commit IPC message.

#![no_std]

use abanto_gui_sdk::{
    build_commit_msg, build_surface_desc, fill_rect_bgra, spatial_transform_at, AbantoCapToken,
    AbantoColorRgba, AbantoEndpointId, AbantoInputEvent, AbantoInputEventKind, AbantoIpcError, AbantoPixelFormat,
    AbantoSharedWindow, AbantoSpatialTransform, AbantoSurfaceDesc, AbantoSurfaceId, AbantoTransport,
    AbantoWindowMode,
};

/// Default sample surface width in pixels.
pub const SAMPLE_WIDTH_PX: u32 = 160;
/// Default sample surface height in pixels.
pub const SAMPLE_HEIGHT_PX: u32 = 120;

/// Minimal stateful GUI window model.
#[derive(Clone, Copy, Debug)]
pub struct HelloGuiWindow {
    /// Compositor-assigned surface identifier.
    pub surface_id: AbantoSurfaceId,
    /// Monotonic frame commit counter.
    pub frame_seq: u64,
    /// Number of pointer press events received by this window.
    pub click_count: u32,
}

impl HelloGuiWindow {
    /// Creates a new unbound window handle.
    pub const fn new(surface_id: AbantoSurfaceId) -> Self {
        Self {
            surface_id,
            frame_seq: 0,
            click_count: 0,
        }
    }

    /// Constructs the initial floating surface descriptor over a shared-memory window.
    pub const fn surface_desc(&self, buffer: AbantoSharedWindow) -> Result<AbantoSurfaceDesc, AbantoIpcError> {
        build_surface_desc(
            SAMPLE_WIDTH_PX,
            SAMPLE_HEIGHT_PX,
            AbantoPixelFormat::Bgra8888,
            AbantoWindowMode::Floating,
            buffer,
        )
    }

    /// Returns the window's initial fixed-point spatial transform.
    pub const fn initial_transform(&self) -> AbantoSpatialTransform {
        spatial_transform_at(64, 48, 0, 1, u16::MAX)
    }

    /// Renders a clean frame into the caller-provided `Bgra8888` pixel slice.
    pub fn render(&mut self, pixels: &mut [u8]) {
        let bg = AbantoColorRgba::new(15, 23, 42, 255);
        let accent = if (self.click_count % 2) == 0 {
            AbantoColorRgba::new(29, 78, 216, 255)
        } else {
            AbantoColorRgba::new(5, 150, 105, 255)
        };
        let panel = AbantoColorRgba::new(248, 250, 252, 255);

        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 0, 0, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, bg);
        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 16, 16, 128, 88, panel);
        fill_rect_bgra(pixels, SAMPLE_WIDTH_PX, SAMPLE_HEIGHT_PX, 32, 32, 96, 24, accent);
    }

    /// Processes a single normalized compositor input event.
    pub fn on_input(&mut self, event: &AbantoInputEvent) {
        if event.kind == (AbantoInputEventKind::PointerButton as u16) && event.value_b == 1 {
            self.click_count = self.click_count.saturating_add(1);
        }
    }

    /// Advances the frame counter and transmits a commit envelope to the compositor.
    pub fn commit<T: AbantoTransport>(
        &mut self,
        self_ep: AbantoEndpointId,
        compositor_ep: AbantoEndpointId,
        auth: AbantoCapToken,
        transport: &mut T,
    ) -> Result<(), AbantoIpcError> {
        self.frame_seq = self.frame_seq.saturating_add(1);
        let msg = build_commit_msg(self_ep, compositor_ep, auth, self.surface_id, self.frame_seq)?;
        transport.send(&msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_core_sdk::{AbantoIpcEnvelope, AbantoKernelError};

    struct DummyCompositor {
        commits: usize,
    }

    impl AbantoTransport for DummyCompositor {
        fn send(&mut self, envelope: &AbantoIpcEnvelope) -> Result<(), AbantoIpcError> {
            envelope.header.validate()?;
            self.commits += 1;
            Ok(())
        }
        fn receive(&mut self, _ep: AbantoEndpointId) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
            Err(AbantoIpcError::QueueFull)
        }
        fn diag_write(&mut self, m: &[u8]) -> Result<usize, AbantoKernelError> {
            Ok(m.len())
        }
    }

    #[test]
    fn gui_window_renders_and_commits() {
        let mut pixels = [0u8; (SAMPLE_WIDTH_PX * SAMPLE_HEIGHT_PX * 4) as usize];
        let mut win = HelloGuiWindow::new(AbantoSurfaceId(7));
        let mut tx = DummyCompositor { commits: 0 };

        win.render(&mut pixels);
        assert_eq!(&pixels[0..4], &[42, 23, 15, 255]);

        let click = AbantoInputEvent {
            surface_id: AbantoSurfaceId(7),
            timestamp_ns: 1000,
            kind: AbantoInputEventKind::PointerButton as u16,
            modifiers: 0,
            value_a: 40,
            value_b: 1,
            value_c: 0,
        };
        win.on_input(&click);
        assert_eq!(win.click_count, 1);

        win.commit(AbantoEndpointId(50), AbantoEndpointId(3), AbantoCapToken(9), &mut tx)
            .expect("commit succeeds");
        assert_eq!(tx.commits, 1);
    }
}
