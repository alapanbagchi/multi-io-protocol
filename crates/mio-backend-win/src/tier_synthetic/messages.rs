//! Targeted `PostMessageW` helpers for Tier 3 window input.

use mio_core::BackendError;
use mio_proto::hid::{
    HID_MOD_LALT, HID_MOD_LCTRL, HID_MOD_LGUI, HID_MOD_LSHIFT, HID_MOD_RALT, HID_MOD_RCTRL,
    HID_MOD_RGUI, HID_MOD_RSHIFT,
};
use mio_proto::{KeyState, ScrollUnit, TextCommitMode};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CONTROL, VK_MENU, VK_RETURN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, PostMessageW, SendMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
    WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_SETTEXT,
};

use super::clipboard_paste::try_clipboard_paste_to_hwnd;
use crate::hid_map::{hid_usage_to_char, WinKeyMapping};

const BULK_PASTE_THRESHOLD_BYTES: usize = 256;

const SHIFT_MASK: u16 = HID_MOD_LSHIFT | HID_MOD_RSHIFT;
const CTRL_MASK: u16 = HID_MOD_LCTRL | HID_MOD_RCTRL;
const ALT_MASK: u16 = HID_MOD_LALT | HID_MOD_RALT;
const WIN_MASK: u16 = HID_MOD_LGUI | HID_MOD_RGUI;
const NON_TEXT_MASK: u16 = CTRL_MASK | ALT_MASK | WIN_MASK;

/// Posts UTF-8 text as `WM_CHAR` messages to a target control window.
///
/// Normalizes `\r\n` and bare `\n` into full `VK_RETURN` down/char/up sequences
/// so both Win32 `Edit` and Windows 11 `RichEditD2DPT` insert real line breaks.
pub(crate) fn post_text_to_hwnd(hwnd: HWND, text: &str) -> Result<(), BackendError> {
    let mut prev_cr = false;
    for ch in text.chars() {
        if ch == '\n' {
            if prev_cr {
                prev_cr = false;
                continue;
            }
            post_enter_sequence(hwnd)?;
            continue;
        }
        if ch == '\r' {
            prev_cr = true;
            post_enter_sequence(hwnd)?;
            continue;
        }
        prev_cr = false;
        let mut units = [0u16; 2];
        for unit in ch.encode_utf16(&mut units) {
            // SAFETY: `hwnd` is a caller-supplied window handle; PostMessageW is
            // asynchronous and subject to normal UIPI rules.
            unsafe { PostMessageW(hwnd, WM_CHAR, WPARAM(usize::from(*unit)), LPARAM(1)) }.map_err(
                |err| BackendError::Fault(format!("PostMessageW(WM_CHAR) failed: {err}")),
            )?;
        }
    }
    Ok(())
}

fn post_enter_sequence(hwnd: HWND) -> Result<(), BackendError> {
    post_key_message(hwnd, VK_RETURN.0, 0x1C, false, false)?;
    // SAFETY: `hwnd` is a valid caller-supplied window handle.
    unsafe { PostMessageW(hwnd, WM_CHAR, WPARAM(0x0D), LPARAM(1)) }
        .map_err(|err| BackendError::Fault(format!("PostMessageW(WM_CHAR CR) failed: {err}")))?;
    post_key_message(hwnd, VK_RETURN.0, 0x1C, false, true)
}

/// Commits text to a target control, replacing Edit content when requested.
pub(crate) fn post_text_commit_with_hint(
    hwnd: HWND,
    is_edit: bool,
    text: &str,
    mode: TextCommitMode,
) -> Result<(), BackendError> {
    if matches!(mode, TextCommitMode::ReplaceValue) && is_edit {
        return replace_edit_text(hwnd, text);
    }
    if is_edit
        && matches!(mode, TextCommitMode::Append)
        && text.len() >= BULK_PASTE_THRESHOLD_BYTES
        && try_clipboard_paste_to_hwnd(hwnd, text)
    {
        return Ok(());
    }
    post_text_to_hwnd(hwnd, text)
}

fn replace_edit_text(hwnd: HWND, text: &str) -> Result<(), BackendError> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut pid = 0u32;
    // SAFETY: `hwnd` is valid and `pid` is a writable output local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    // SAFETY: GetCurrentProcessId has no preconditions.
    let same_process = pid != 0 && pid == unsafe { GetCurrentProcessId() };
    if same_process {
        let ptr = wide.as_ptr();
        // SAFETY: Same-process EDIT control accepts synchronous EM messages
        // with a pointer valid for the duration of this call.
        unsafe {
            SendMessageW(hwnd, EM_SETSEL, WPARAM(0), LPARAM(-1));
            SendMessageW(hwnd, EM_REPLACESEL, WPARAM(1), LPARAM(ptr as isize));
        }
        return Ok(());
    }
    // SAFETY: WM_SETTEXT is marshalled by user32 across process boundaries.
    let result =
        unsafe { SendMessageW(hwnd, WM_SETTEXT, WPARAM(0), LPARAM(wide.as_ptr() as isize)) };
    if result.0 != 0 {
        Ok(())
    } else {
        post_text_to_hwnd(hwnd, text)
    }
}

/// Posts a HID-mapped key event and matching character/modifier messages.
pub(crate) fn post_key_to_hwnd(
    hwnd: HWND,
    usage: u32,
    mapping: WinKeyMapping,
    state: KeyState,
    modifiers: u16,
) -> Result<(), BackendError> {
    if matches!(state, KeyState::Up) {
        post_key_message(hwnd, mapping.vk, mapping.scan_code, mapping.extended, true)?;
        post_modifier_keys(hwnd, modifiers, true)?;
        return Ok(());
    }
    if matches!(state, KeyState::Down) {
        post_modifier_keys(hwnd, modifiers, false)?;
    }
    post_key_message(hwnd, mapping.vk, mapping.scan_code, mapping.extended, false)?;
    if modifiers & NON_TEXT_MASK == 0 {
        if let Some(unit) = char_for_usage(usage, mapping.vk, modifiers) {
            // SAFETY: `hwnd` is a caller-supplied window handle.
            unsafe { PostMessageW(hwnd, WM_CHAR, WPARAM(usize::from(unit)), LPARAM(1)) }
                .map_err(|err| BackendError::Fault(format!("PostMessageW(char) failed: {err}")))?;
        }
    }
    Ok(())
}

/// Posts wheel messages in screen coordinates to a targeted window.
pub(crate) fn post_mouse_wheel_to_hwnd(
    hwnd: HWND,
    px: i32,
    py: i32,
    dx: f32,
    dy: f32,
    unit: ScrollUnit,
) -> Result<(), BackendError> {
    let scale = match unit {
        ScrollUnit::Lines => 120.0,
        ScrollUnit::Pixels => 1.0,
    };
    let vertical = (dy * scale).round() as i32;
    let horizontal = (dx * scale).round() as i32;
    let packed = ((py as u32 & 0xFFFF) << 16) | (px as u32 & 0xFFFF);
    let lparam = LPARAM(packed as isize);

    if vertical != 0 {
        let delta = usize::from(vertical as i16 as u16) << 16;
        // SAFETY: `hwnd` is a valid target window handle.
        unsafe { PostMessageW(hwnd, WM_MOUSEWHEEL, WPARAM(delta), lparam) }
            .map_err(|err| BackendError::Fault(format!("PostMessageW(wheel) failed: {err}")))?;
    }
    if horizontal != 0 {
        let delta = usize::from(horizontal as i16 as u16) << 16;
        // SAFETY: `hwnd` is a valid target window handle.
        unsafe { PostMessageW(hwnd, WM_MOUSEHWHEEL, WPARAM(delta), lparam) }
            .map_err(|err| BackendError::Fault(format!("PostMessageW(hwheel) failed: {err}")))?;
    }
    Ok(())
}

fn post_key_message(
    hwnd: HWND,
    vk: u16,
    scan_code: u16,
    extended: bool,
    up: bool,
) -> Result<(), BackendError> {
    let message = if up { WM_KEYUP } else { WM_KEYDOWN };
    let mut lparam: usize = 1 | ((usize::from(scan_code) & 0xFF) << 16);
    if extended {
        lparam |= 1 << 24;
    }
    if up {
        lparam |= (1 << 30) | (1 << 31);
    }
    // SAFETY: `hwnd` is a valid caller-supplied window handle.
    unsafe {
        PostMessageW(
            hwnd,
            message,
            WPARAM(usize::from(vk)),
            LPARAM(lparam as isize),
        )
    }
    .map_err(|err| BackendError::Fault(format!("PostMessageW(key) failed: {err}")))
}

fn post_modifier_keys(hwnd: HWND, modifiers: u16, up: bool) -> Result<(), BackendError> {
    if modifiers & SHIFT_MASK != 0 {
        post_key_message(hwnd, VK_SHIFT.0, 0x2A, false, up)?;
    }
    if modifiers & CTRL_MASK != 0 {
        post_key_message(hwnd, VK_CONTROL.0, 0x1D, false, up)?;
    }
    if modifiers & ALT_MASK != 0 {
        post_key_message(hwnd, VK_MENU.0, 0x38, false, up)?;
    }
    Ok(())
}

fn char_for_usage(usage: u32, vk: u16, modifiers: u16) -> Option<u16> {
    if vk == VK_BACK.0 {
        return Some(0x08);
    }
    if vk == VK_RETURN.0 {
        return Some(0x0D);
    }
    if vk == VK_TAB.0 {
        return Some(0x09);
    }
    let shift = modifiers & SHIFT_MASK != 0;
    hid_usage_to_char(usage, shift)
}
