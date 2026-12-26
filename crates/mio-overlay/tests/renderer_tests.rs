//! Integration tests for the overlay renderer lifecycle and Win32 click-through.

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

#[cfg(windows)]
mod common;

#[cfg(windows)]
#[test]
fn windows_overlay_window_is_click_through_and_capture_excluded() {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use mio_overlay::{OverlayStateStore, WindowsOverlayRenderer};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongW, WindowFromPoint, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    let state = Arc::new(OverlayStateStore::new());
    state.upsert_seat(common::seat(1));
    state.update_cursor_pos(1, 200.0, 200.0);

    let mut renderer = WindowsOverlayRenderer::new(Arc::clone(&state));
    renderer.start().expect("overlay renderer should start");
    renderer.request_redraw();
    thread::sleep(Duration::from_millis(80));

    let class_w: Vec<u16> = "MIOOverlayClass\0".encode_utf16().collect();
    let title_w: Vec<u16> = "MIO Overlay\0".encode_utf16().collect();
    // SAFETY: both slices are NUL-terminated UTF-16 strings valid for the call.
    let overlay_hwnd = unsafe {
        FindWindowW(
            PCWSTR::from_raw(class_w.as_ptr()),
            PCWSTR::from_raw(title_w.as_ptr()),
        )
    }
    .expect("live MIOOverlayClass window must exist");
    assert!(!overlay_hwnd.is_invalid());

    // SAFETY: `overlay_hwnd` is the live window found above.
    let ex_style = unsafe { GetWindowLongW(overlay_hwnd, GWL_EXSTYLE) } as u32;
    let required = (WS_EX_LAYERED
        | WS_EX_TRANSPARENT
        | WS_EX_NOACTIVATE
        | WS_EX_TOPMOST
        | WS_EX_NOREDIRECTIONBITMAP)
        .0;
    assert_eq!(
        ex_style & required,
        required,
        "overlay window must keep WS_EX_LAYERED | WS_EX_TRANSPARENT for cross-process click-through"
    );

    for (x, y) in [(200, 200), (400, 300)] {
        // SAFETY: `WindowFromPoint` takes a by-value screen point with no pointers.
        let hit = unsafe { WindowFromPoint(POINT { x, y }) };
        assert_ne!(
            hit, overlay_hwnd,
            "overlay HWND must never intercept mouse hit-testing at ({x}, {y})"
        );
    }

    assert!(
        renderer.is_capture_excluded(),
        "WDA_EXCLUDEFROMCAPTURE should stay active on Windows 10 2004+"
    );

    renderer.shutdown();
}
