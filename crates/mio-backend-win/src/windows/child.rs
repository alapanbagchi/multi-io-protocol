//! Occlusion-safe child control resolution and screen/client conversion.

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    ChildWindowFromPointEx, EnumChildWindows, GetClassNameW, GetGUIThreadInfo, GetWindowRect,
    GetWindowThreadProcessId, IsChild, IsWindowVisible, CWP_FLAGS, CWP_SKIPDISABLED,
    CWP_SKIPINVISIBLE, GUITHREADINFO,
};

const MAX_CHILD_DEPTH: usize = 16;

/// Converts a physical screen point into client coordinates of `hwnd`.
#[must_use]
pub(crate) fn screen_to_client(hwnd: HWND, px: i32, py: i32) -> Option<(i32, i32)> {
    let mut point = POINT { x: px, y: py };
    // SAFETY: `hwnd` is a valid caller-supplied handle and `point` is a local.
    if unsafe { ScreenToClient(hwnd, &mut point) }.as_bool() {
        Some((point.x, point.y))
    } else {
        None
    }
}

/// Resolves the deepest interactive child of `root` under a physical point.
///
/// Geometry resolution works even when `root` is occluded by another window.
/// Otherwise focus ownership and the first visible enabled Edit/RichEdit child
/// are used as fallbacks so keyboard/text delivery reaches the right control.
#[must_use]
pub(crate) fn resolve_input_child(root: HWND, physical_point: Option<(i32, i32)>) -> HWND {
    if let Some((px, py)) = physical_point {
        if let Some(child) = child_from_screen_point(root, px, py) {
            return child;
        }
    }
    if let Some(focused) = focused_child(root) {
        return focused;
    }
    preferred_edit_child(root).unwrap_or(root)
}

fn child_from_screen_point(root: HWND, px: i32, py: i32) -> Option<HWND> {
    let mut rect = RECT::default();
    // SAFETY: `root` is a valid window and `rect` is a writable local.
    unsafe { GetWindowRect(root, &mut rect) }.ok()?;
    if px < rect.left || px >= rect.right || py < rect.top || py >= rect.bottom {
        return None;
    }
    let flags = CWP_FLAGS(CWP_SKIPINVISIBLE.0 | CWP_SKIPDISABLED.0);
    let mut current = root;
    for _ in 0..MAX_CHILD_DEPTH {
        let (cx, cy) = screen_to_client(current, px, py)?;
        // SAFETY: `current` is a valid window and `POINT` uses its client coords.
        let child = unsafe { ChildWindowFromPointEx(current, POINT { x: cx, y: cy }, flags) };
        if child.is_invalid() || child == current {
            break;
        }
        current = child;
    }
    Some(current)
}

fn focused_child(root: HWND) -> Option<HWND> {
    // SAFETY: `root` is valid and passing NULL receives only the thread id.
    let thread_id = unsafe { GetWindowThreadProcessId(root, None) };
    if thread_id == 0 {
        return None;
    }
    let mut info = GUITHREADINFO {
        cbSize: u32::try_from(core::mem::size_of::<GUITHREADINFO>()).ok()?,
        ..Default::default()
    };
    // SAFETY: `info` is properly sized and filled by GetGUIThreadInfo.
    unsafe { GetGUIThreadInfo(thread_id, &mut info) }.ok()?;
    let focus = info.hwndFocus;
    if focus.is_invalid() {
        return None;
    }
    // SAFETY: `root` and `focus` are non-null window handles.
    if focus == root || unsafe { IsChild(root, focus) }.as_bool() {
        Some(focus)
    } else {
        None
    }
}

fn preferred_edit_child(root: HWND) -> Option<HWND> {
    let mut found: Option<HWND> = None;
    let lparam = LPARAM((&raw mut found) as isize);
    // SAFETY: The callback only accesses `found` while this call is active.
    let _ = unsafe { EnumChildWindows(root, Some(prefer_edit_callback), lparam) };
    found
}

unsafe extern "system" fn prefer_edit_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = lparam.0 as *mut Option<HWND>;
    if found.is_null() {
        return BOOL(0);
    }
    // SAFETY: IsWindowVisible/IsWindowEnabled accept any window handle.
    let interactive = unsafe { IsWindowVisible(hwnd).as_bool() && IsWindowEnabled(hwnd).as_bool() };
    if interactive && is_edit_class(hwnd) {
        // SAFETY: `found` points to the caller's stack slot for this call.
        unsafe { *found = Some(hwnd) };
        return BOOL(0);
    }
    BOOL(1)
}

/// Returns whether `hwnd` is a Win32 Edit or RichEdit control.
#[must_use]
pub(crate) fn is_edit_class(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 128];
    // SAFETY: `buffer` is a writable slice and `hwnd` is a window handle.
    let len = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if len <= 0 {
        return false;
    }
    let count = usize::try_from(len).unwrap_or(0).min(buffer.len());
    let name = String::from_utf16_lossy(&buffer[..count]);
    name.eq_ignore_ascii_case("Edit") || name.to_ascii_lowercase().starts_with("richedit")
}
