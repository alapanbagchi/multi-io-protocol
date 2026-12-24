//! Overlay message-loop wakeups and event translation.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, TranslateMessage, MSG,
    PM_REMOVE, WM_APP, WM_DISPLAYCHANGE, WM_QUIT, WM_TIMER,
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
        // SAFETY: `msg` is a valid writable stack `MSG`; a null `HWND` filters only
        // the calling thread's message queue and `GetMessageW` initializes `msg`.
        let result = unsafe { GetMessageW(&mut msg, None::<&HWND>, 0, 0) };
        if result.0 <= 0 {
            return None;
        }
        match msg.message {
            WM_APP_REDRAW => return Some(WindowEvent::Redraw),
            WM_TIMER => return Some(WindowEvent::Tick),
            WM_DISPLAYCHANGE => return Some(WindowEvent::DisplayChange),
            // SAFETY: `msg` was initialized by `GetMessageW` on this thread and is
            // only translated and dispatched back to this thread's window procedure.
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
}

/// Returns the current OS thread id for `PostThreadMessageW` wakeups.
pub(super) fn current_thread_id() -> u32 {
    // SAFETY: `GetCurrentThreadId` takes no arguments and returns the current
    // thread's id without dereferencing any pointer or handle.
    unsafe { GetCurrentThreadId() }
}

/// Posts a redraw wakeup to the render thread.
pub(super) fn post_redraw(thread_id: u32) -> bool {
    // SAFETY: `thread_id` is a non-zero id obtained from `GetCurrentThreadId`;
    // the message carries no pointers and is posted to that thread's queue.
    thread_id != 0
        && unsafe { PostThreadMessageW(thread_id, WM_APP_REDRAW, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Non-blocking drain of queued `WM_APP_REDRAW` wakeups only.
pub(super) fn drain_pending_redraws() {
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` is valid writable stack storage; `PeekMessageW` only
        // inspects the calling thread's queue and writes the result into `msg`.
        let found = unsafe {
            PeekMessageW(
                &mut msg,
                None::<&HWND>,
                WM_APP_REDRAW,
                WM_APP_REDRAW,
                PM_REMOVE,
            )
        };
        if found.0 == 0 {
            break;
        }
    }
}

/// Posts `WM_QUIT` to the render thread so its message loop exits cleanly.
pub(super) fn post_quit(thread_id: u32) -> bool {
    // SAFETY: `thread_id` is a non-zero id published by the render thread;
    // posting `WM_QUIT` carries no pointers and only targets that thread's queue.
    thread_id != 0
        && unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
}
