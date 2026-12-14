//! Raw Input classification and emergency-hook event helpers.

use std::mem::size_of;
use std::sync::atomic::Ordering;

use mio_proto::HumanActivityKind;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEKEYBOARD,
    RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW, WM_CLOSE};

use super::window::WatcherContext;
use super::HumanWatcherEvent;

const HOTKEY_ID: i32 = 0x4D49;

pub(super) fn handle_raw_input(context: &WatcherContext, lparam: LPARAM) {
    let kind = classify_raw_input(lparam).unwrap_or(HumanActivityKind::Pointer);
    let now = crate::now_ns();
    context.last_human_input_ns.store(now, Ordering::Release);
    let (x, y) = cursor_position();
    let _ = context
        .events
        .send(HumanWatcherEvent::Activity { kind, x, y });
}

fn classify_raw_input(lparam: LPARAM) -> Option<HumanActivityKind> {
    let mut raw = RAWINPUT::default();
    let mut size = u32::try_from(size_of::<RAWINPUT>()).ok()?;
    let hdr = u32::try_from(size_of::<RAWINPUTHEADER>()).ok()?;
    let handle = HRAWINPUT(lparam.0 as *mut core::ffi::c_void);
    let buf = (&raw mut raw).cast();
    // SAFETY: `raw` is a properly aligned writable buffer of `size` bytes.
    let got = unsafe { GetRawInputData(handle, RID_INPUT, Some(buf), &mut size, hdr) };
    if got == u32::MAX || got < hdr {
        return None;
    }
    match raw.header.dwType {
        t if t == RIM_TYPEMOUSE.0 => Some(HumanActivityKind::Pointer),
        t if t == RIM_TYPEKEYBOARD.0 => Some(HumanActivityKind::Keyboard),
        _ => None,
    }
}

fn cursor_position() -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid output buffer for GetCursorPos.
    unsafe { GetCursorPos(&mut point) }.map_or((0, 0), |_| (point.x, point.y))
}

/// Requests clean shutdown of a watcher message-only window.
pub(super) fn post_quit(hwnd: HWND) {
    // SAFETY: Posting WM_CLOSE lets the watcher WndProc quit its own message loop.
    unsafe {
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Sends the emergency stop event from a WM_HOTKEY dispatch.
pub(super) fn send_emergency_stop(context: &WatcherContext) {
    let _ = context.events.send(HumanWatcherEvent::EmergencyStopHotkey);
}

/// Sends the display topology change event from a WM_DISPLAYCHANGE/WM_DPICHANGED dispatch.
pub(super) fn send_display_topology_changed(context: &WatcherContext) {
    let _ = context
        .events
        .send(HumanWatcherEvent::DisplayTopologyChanged);
}

/// Returns whether a window message id is a registered watcher hotkey.
pub(super) fn is_hotkey_message(wparam: WPARAM) -> bool {
    wparam.0 == usize::try_from(HOTKEY_ID).unwrap_or(0)
}
