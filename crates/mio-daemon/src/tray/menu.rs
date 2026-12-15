//! Win32 tray icon data, handle conversions, and right-click popup menu.

use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{NOTIFYICONDATAW, NOTIFY_ICON_DATA_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
    TrackPopupMenu, HICON, HMENU, MENU_ITEM_FLAGS, MF_SEPARATOR, MF_STRING, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
};

use super::TrayCommand;

pub(super) const TRAY_ICON_ID: u32 = 1;
pub(super) const WM_TRAY_ICON: u32 = WM_APP + 1;
pub(super) const WM_TRAY_REFRESH: u32 = WM_APP + 2;

const MENU_ESTOP: usize = 1;
const MENU_RESUME: usize = 2;
const MENU_TOGGLE: usize = 3;
const MENU_QUIT: usize = 4;

pub(super) fn notify_data(
    hwnd: HWND,
    icon: HICON,
    flags: NOTIFY_ICON_DATA_FLAGS,
    tip: &str,
) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: flags,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: icon,
        ..Default::default()
    };
    let units: Vec<u16> = tip.encode_utf16().take(127).collect();
    data.szTip[..units.len()].copy_from_slice(&units);
    data
}

pub(super) fn hwnd_to_u64(hwnd: HWND) -> u64 {
    hwnd.0 as usize as u64
}

pub(super) fn u64_to_hwnd(raw: u64) -> Option<HWND> {
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(usize::try_from(raw).ok()? as *mut core::ffi::c_void);
    (!hwnd.is_invalid()).then_some(hwnd)
}

/// Shows the right-click tray popup menu and returns the chosen command.
pub(super) unsafe fn show_popup_menu(hwnd: HWND) -> Option<TrayCommand> {
    // SAFETY: CreatePopupMenu has no preconditions.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return None;
    };
    append_menu(menu, MF_STRING, MENU_ESTOP, "Emergency Stop");
    append_menu(menu, MF_STRING, MENU_RESUME, "Resume Seats");
    append_menu(menu, MF_STRING, MENU_TOGGLE, "Toggle Overlay");
    append_menu(menu, MF_SEPARATOR, 0, "");
    append_menu(menu, MF_STRING, MENU_QUIT, "Quit");

    let mut point = POINT::default();
    // SAFETY: `point` is a valid out pointer and `hwnd` is our live window.
    let _ = unsafe {
        let _ = GetCursorPos(&mut point);
        SetForegroundWindow(hwnd)
    };
    // SAFETY: `menu` is live and `hwnd` owns foreground state.
    let selected = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            None,
        )
    }
    .0 as usize;
    // SAFETY: Both calls take valid handles owned by this function.
    unsafe {
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }

    match selected {
        MENU_ESTOP => Some(TrayCommand::EmergencyStop),
        MENU_RESUME => Some(TrayCommand::ResumeSeats),
        MENU_TOGGLE => Some(TrayCommand::ToggleOverlay),
        MENU_QUIT => Some(TrayCommand::Quit),
        _ => None,
    }
}

fn append_menu(menu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, label: &str) {
    let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `menu` is live and `wide` is a valid NUL-terminated UTF-16 string.
    let _ = unsafe { AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr())) };
}
