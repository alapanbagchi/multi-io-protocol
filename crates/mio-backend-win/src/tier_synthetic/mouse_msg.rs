//! Per-window targeted mouse messages and bound-seat button mask helpers.

use mio_core::BackendError;
use mio_proto::MouseButton;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1, XBUTTON2,
};

use crate::windows::screen_to_client;

const MK_LBUTTON: u32 = 0x0001;
const MK_RBUTTON: u32 = 0x0002;
const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;
const MK_MBUTTON: u32 = 0x0010;
const MK_XBUTTON1: u32 = 0x0020;
const MK_XBUTTON2: u32 = 0x0040;

/// Returns the Win32 `MK_*` button mask bit for a MIO mouse button.
#[must_use]
pub(crate) const fn button_mk_mask(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => MK_LBUTTON,
        MouseButton::Right => MK_RBUTTON,
        MouseButton::Middle => MK_MBUTTON,
        MouseButton::X1 => MK_XBUTTON1,
        MouseButton::X2 => MK_XBUTTON2,
    }
}

/// Updates a Win32 `MK_*` mask for a button press or release.
#[must_use]
pub(crate) const fn update_button_mask(mask: u32, button: MouseButton, down: bool) -> u32 {
    let bit = button_mk_mask(button);
    if down {
        mask | bit
    } else {
        mask & !bit
    }
}

/// Posts `WM_MOUSEMOVE` in client coordinates to a targeted child window.
pub(crate) fn post_mouse_move_to_hwnd(
    hwnd: HWND,
    px: i32,
    py: i32,
    button_mask: u32,
) -> Result<(), BackendError> {
    let (cx, cy) = client_point(hwnd, px, py)?;
    post_message(
        hwnd,
        WM_MOUSEMOVE,
        WPARAM(button_mask as usize),
        packed(cx, cy),
    )
}

/// Posts a mouse button down/up message to a targeted child window.
pub(crate) fn post_mouse_button_to_hwnd(
    hwnd: HWND,
    button: MouseButton,
    down: bool,
    px: i32,
    py: i32,
    button_mask: u32,
) -> Result<(), BackendError> {
    let (cx, cy) = client_point(hwnd, px, py)?;
    let lparam = packed(cx, cy);
    let message = match (button, down) {
        (MouseButton::Left, true) => WM_LBUTTONDOWN,
        (MouseButton::Left, false) => WM_LBUTTONUP,
        (MouseButton::Right, true) => WM_RBUTTONDOWN,
        (MouseButton::Right, false) => WM_RBUTTONUP,
        (MouseButton::Middle, true) => WM_MBUTTONDOWN,
        (MouseButton::Middle, false) => WM_MBUTTONUP,
        (MouseButton::X1 | MouseButton::X2, true) => WM_XBUTTONDOWN,
        (MouseButton::X1 | MouseButton::X2, false) => WM_XBUTTONUP,
    };
    let wparam = match button {
        MouseButton::X1 => (button_mask as usize) | (usize::from(XBUTTON1) << 16),
        MouseButton::X2 => (button_mask as usize) | (usize::from(XBUTTON2) << 16),
        _ => (button_mask & !(MK_SHIFT | MK_CONTROL)) as usize,
    };
    post_message(hwnd, message, WPARAM(wparam), lparam)
}

fn client_point(hwnd: HWND, px: i32, py: i32) -> Result<(i32, i32), BackendError> {
    screen_to_client(hwnd, px, py)
        .ok_or_else(|| BackendError::Fault("ScreenToClient failed for target window".to_owned()))
}

const fn packed(cx: i32, cy: i32) -> LPARAM {
    let packed = ((cy as u32 & 0xFFFF) << 16) | (cx as u32 & 0xFFFF);
    LPARAM(packed as isize)
}

fn post_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Result<(), BackendError> {
    // SAFETY: `hwnd` is a caller-supplied window handle and PostMessageW is
    // asynchronous with no borrowed pointers.
    unsafe { PostMessageW(hwnd, message, wparam, lparam) }
        .map_err(|err| BackendError::Fault(format!("PostMessageW(mouse) failed: {err}")))
}
