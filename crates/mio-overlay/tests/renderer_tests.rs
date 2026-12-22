//! Integration tests for the headless overlay renderer lifecycle.

use mio_overlay::{NullOverlayRenderer, OverlayRenderer};

#[test]
fn null_overlay_renderer_tracks_lifecycle_and_redraws() {
    let mut renderer: Box<dyn OverlayRenderer> = Box::new(NullOverlayRenderer::new());
    assert!(!renderer.is_capture_excluded());
    renderer.start().unwrap();
    renderer.request_redraw();
    renderer.request_redraw();
    assert!(!renderer.is_capture_excluded());
    renderer.shutdown();

    let typed = NullOverlayRenderer::new();
    assert!(!typed.is_started());
    assert_eq!(typed.redraw_requests(), 0);
}
