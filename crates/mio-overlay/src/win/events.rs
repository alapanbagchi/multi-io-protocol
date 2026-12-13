//! Overlay message-loop wakeups and event translation.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG, WM_APP,
    WM_DISPLAYCHANGE, WM_QUIT, WM_TIMER,
};

const WM_APP_REDRAW: u32 = WM_APP + 1;

/// Message-loop events surfaced to the renderer thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowEvent {
    /// 60 Hz timer tick.
    Tick,
    /// An explicit redraw was requested from another thread.
    Redraw,
    /// Display geometry or DPI changed.
    DisplayChange,
}

/// Blocks until a render-loop event arrives, returning `None` on `WM_QUIT`.
pub(super) fn wait_for_event() -> Option<WindowEvent> {
    loop {
        let mut msg = MSG::default();
        let result = unsafe { GetMessageW(&mut msg, None::<&HWND>, 0, 0) };
        if result.0 <= 0 {
            return None;
        }
        match msg.message {
            WM_APP_REDRAW => return Some(WindowEvent::Redraw),
            WM_TIMER => return Some(WindowEvent::Tick),
            WM_DISPLAYCHANGE => return Some(WindowEvent::DisplayChange),
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
}

/// Returns the current OS thread id for `PostThreadMessageW` wakeups.
pub(super) fn current_thread_id() -> u32 {
    unsafe { GetCurrentThreadId() }
}

/// Posts a redraw wakeup to the render thread.
pub(super) fn post_redraw(thread_id: u32) -> bool {
    thread_id != 0
        && unsafe { PostThreadMessageW(thread_id, WM_APP_REDRAW, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Posts `WM_QUIT` to the render thread so its message loop exits cleanly.
pub(super) fn post_quit(thread_id: u32) -> bool {
    thread_id != 0
        && unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
}
