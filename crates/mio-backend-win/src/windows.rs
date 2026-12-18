//! Top-level window enumeration, process metadata, and hit-testing helpers.

#![cfg(windows)]

use mio_proto::{DeliveryTier, Rect, WindowInfo};
use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, WindowFromPoint, GA_ROOT,
};

mod child;
mod child_cache;

use crate::policy_probe::{probe_hwnd_security, security_blocked};
use crate::raii::{hwnd_to_u64, OwnedHandle};

pub(crate) use child::{is_edit_class, resolve_input_child, screen_to_client};
pub(crate) use child_cache::resolve_input_child_cached;

/// Enumerates visible top-level windows with non-empty bounds.
#[must_use]
pub fn enumerate_windows() -> Vec<WindowInfo> {
    let mut handles: Vec<HWND> = Vec::new();
    let lparam = LPARAM((&raw mut handles) as isize);
    // SAFETY: The callback only dereferences the pointer passed in `lparam`
    // while this call is active.
    let _ = unsafe { EnumWindows(Some(enum_window_callback), lparam) };

    let mut windows = Vec::with_capacity(handles.len());
    for hwnd in handles {
        if let Some(info) = describe_window(hwnd) {
            windows.push(info);
        }
    }
    windows
}

unsafe extern "system" fn enum_window_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let handles = lparam.0 as *mut Vec<HWND>;
    if handles.is_null() {
        return BOOL(1);
    }
    // SAFETY: The pointer came from `enumerate_windows` and outlives this call.
    let list = unsafe { &mut *handles };
    // SAFETY: IsWindowVisible takes a window handle supplied by EnumWindows.
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        list.push(hwnd);
    }
    BOOL(1)
}

fn describe_window(hwnd: HWND) -> Option<WindowInfo> {
    // SAFETY: `hwnd` came from EnumWindows; the output rectangle is a stack local.
    let mut rect = Default::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width <= 0 || height <= 0 {
        return None;
    }

    let pid = window_pid(hwnd).unwrap_or(0);
    let title = window_title(hwnd);
    let security = probe_hwnd_security(hwnd);
    let blocked = security_blocked(&security);
    let resolved_tier = if blocked {
        DeliveryTier::BlockedByPolicy
    } else {
        DeliveryTier::SemanticDirect
    };
    let policy_flags = security_policy_flags(&security);

    Some(WindowInfo {
        window_id: hwnd_to_u64(hwnd),
        pid,
        title,
        app_id: security.process_name,
        bounds: Rect {
            x: rect.left,
            y: rect.top,
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
        },
        resolved_tier,
        policy_flags,
    })
}

fn security_policy_flags(security: &mio_core::TargetSecurityInfo) -> u32 {
    let mut flags = 0u32;
    if security.is_protected_process {
        flags |= 1;
    }
    if security.is_elevated_uipi {
        flags |= 2;
    }
    if security.is_fullscreen_exclusive {
        flags |= 4;
    }
    flags
}

/// Returns whether a window handle currently identifies a live window.
#[must_use]
pub(crate) fn is_window(hwnd: HWND) -> bool {
    // SAFETY: IsWindow accepts any handle value and never dereferences it.
    unsafe { IsWindow(hwnd) }.as_bool()
}

/// Returns the process identifier owning a top-level window.
#[must_use]
pub(crate) fn window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: `hwnd` is a valid window handle and `pid` is a valid output local.
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if thread_id == 0 || pid == 0 {
        None
    } else {
        Some(pid)
    }
}

/// Reads the title of a window as a UTF-8 string.
#[must_use]
pub(crate) fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: `buffer` is a valid writable UTF-16 slice and `hwnd` is a window.
    let len = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if len <= 0 {
        return String::new();
    }
    let count = usize::try_from(len).unwrap_or(0).min(buffer.len());
    String::from_utf16_lossy(&buffer[..count])
}

/// Resolves the executable base name for a process identifier.
#[must_use]
pub(crate) fn process_name_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: OpenProcess only queries a process handle; no memory is touched.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let handle = OwnedHandle::new(handle)?;
    full_process_name(handle.raw())
}

/// Resolves the executable base name for a process handle.
#[must_use]
pub(crate) fn process_name_for_handle(
    handle: windows::Win32::Foundation::HANDLE,
) -> Option<String> {
    full_process_name(handle)
}

fn full_process_name(handle: windows::Win32::Foundation::HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = u32::try_from(buffer.len()).ok()?;
    // SAFETY: `buffer` is writable for `len` UTF-16 units and `handle` has
    // PROCESS_QUERY_LIMITED_INFORMATION access.
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    let path = String::from_utf16_lossy(&buffer[..usize::try_from(len).ok()?]);
    let base = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path.as_str())
        .to_owned();
    Some(base)
}

/// Finds a visible top-level window owned by `pid`.
#[must_use]
pub(crate) fn find_window_for_pid(pid: u32) -> Option<HWND> {
    enumerate_windows()
        .into_iter()
        .find(|info| info.pid == pid)
        .and_then(|info| crate::raii::u64_to_hwnd(info.window_id))
}

/// Resolves the top-level window under a physical virtual-desktop point.
#[must_use]
pub fn window_from_physical_point(px: i32, py: i32) -> Option<HWND> {
    let hit = raw_window_from_point(px, py)?;
    // SAFETY: GetAncestor walks the parent chain of a valid window handle.
    let root = unsafe { GetAncestor(hit, GA_ROOT) };
    if root.is_invalid() {
        Some(hit)
    } else {
        Some(root)
    }
}

fn raw_window_from_point(px: i32, py: i32) -> Option<HWND> {
    // SAFETY: WindowFromPoint takes a plain POINT value and returns a handle.
    let hit = unsafe { WindowFromPoint(POINT { x: px, y: py }) };
    if hit.is_invalid() {
        None
    } else {
        Some(hit)
    }
}
