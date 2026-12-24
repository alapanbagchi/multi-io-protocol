//! Overlay window procedure handling click-through hit testing.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, HTTRANSPARENT, WM_NCHITTEST};

/// Window procedure that keeps the overlay click-through via `HTTRANSPARENT`.
// SAFETY: Windows only calls this registered `WNDPROC` for live windows created
// with `wnd_proc` as their procedure, passing valid OS-provided message values.
pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    // SAFETY: `hwnd` and message parameters were delivered by the OS message
    // dispatcher for a live window of this registered class and are forwarded
    // unchanged to the default window procedure.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
