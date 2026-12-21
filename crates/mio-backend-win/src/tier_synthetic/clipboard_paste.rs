//! Human-safe clipboard-swap bulk paste for Win32 Edit/RichEdit controls.

use std::mem::size_of;
use std::sync::Mutex;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_PASTE,
};

const CF_UNICODETEXT_FORMAT: u32 = 13;
const PASTE_TIMEOUT_MS: u32 = 150;
const RESTORE_ATTEMPTS: usize = 5;
const RESTORE_RETRY_DELAY: Duration = Duration::from_millis(10);
const CLIPBOARD_SETTLE_DELAY: Duration = Duration::from_millis(5);

/// Serializes clipboard swaps between concurrent agents.
static CLIPBOARD_SWAP_LOCK: Mutex<()> = Mutex::new(());

/// Restores the human clipboard when dropped, even if the paste failed.
struct ClipboardGuard {
    saved_text: Option<Vec<u16>>,
}

impl ClipboardGuard {
    fn swap_in(text: &str) -> Option<Self> {
        // SAFETY: Opening the clipboard with no owner window is valid on this thread.
        unsafe { OpenClipboard(HWND::default()) }.ok()?;
        let saved_text = read_clipboard_text();
        let installed = store_text(&normalize_crlf(text));
        let closed = unsafe { CloseClipboard() };
        let guard = Self { saved_text };
        (installed && closed.is_ok()).then_some(guard)
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        restore_clipboard(self.saved_text.as_deref());
    }
}

/// Inserts `text` into `hwnd` via `WM_PASTE` while preserving the human clipboard.
///
/// Returns `true` only when the clipboard swap and the bounded `WM_PASTE`
/// succeeded; callers must fall back to direct message posting on `false`.
pub(crate) fn try_clipboard_paste_to_hwnd(hwnd: HWND, text: &str) -> bool {
    let _lock = CLIPBOARD_SWAP_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(_guard) = ClipboardGuard::swap_in(text) else {
        return false;
    };
    // Let clipboard listeners (history/cloud sync) release the clipboard after
    // our CloseClipboard before the target control opens it inside WM_PASTE.
    std::thread::sleep(CLIPBOARD_SETTLE_DELAY);
    // SAFETY: `hwnd` is a caller-supplied handle; the timeout prevents hangs.
    let result = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_PASTE,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            PASTE_TIMEOUT_MS,
            None,
        )
    };
    result.0 != 0
}

fn read_clipboard_text() -> Option<Vec<u16>> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT_FORMAT) }.is_err() {
        return None;
    }
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT_FORMAT) }.ok()?;
    let hglobal = HGLOBAL(handle.0);
    let max_units = unsafe { GlobalSize(hglobal) } / size_of::<u16>();
    let ptr = unsafe { GlobalLock(hglobal) } as *const u16;
    if ptr.is_null() || max_units == 0 {
        return None;
    }
    // SAFETY: The locked clipboard block holds `max_units` UTF-16 units.
    let units = unsafe {
        let mut len = 0usize;
        while len < max_units && *ptr.add(len) != 0 {
            len += 1;
        }
        let units = std::slice::from_raw_parts(ptr, len).to_vec();
        let _ = GlobalUnlock(hglobal);
        units
    };
    Some(units)
}

/// Replaces clipboard contents with `units`; caller must hold the clipboard open.
fn store_text(units: &[u16]) -> bool {
    let Some(hglobal) = alloc_global(units) else {
        return false;
    };
    let emptied = unsafe { EmptyClipboard() }.is_ok();
    // SAFETY: `hglobal` is a moveable global block handed to the clipboard on success.
    let stored =
        emptied && unsafe { SetClipboardData(CF_UNICODETEXT_FORMAT, HANDLE(hglobal.0)) }.is_ok();
    if !stored {
        free_global(hglobal);
    }
    stored
}

fn restore_clipboard(saved_text: Option<&[u16]>) {
    for attempt in 0..RESTORE_ATTEMPTS {
        // SAFETY: Re-opening the clipboard on this thread to restore prior contents.
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            if let Some(units) = saved_text {
                let mut terminated = Vec::with_capacity(units.len() + 1);
                terminated.extend_from_slice(units);
                terminated.push(0);
                let _ = store_text(&terminated);
            } else {
                let _ = unsafe { EmptyClipboard() };
            }
            let _ = unsafe { CloseClipboard() };
            return;
        }
        if attempt + 1 < RESTORE_ATTEMPTS {
            std::thread::sleep(RESTORE_RETRY_DELAY);
        }
    }
}

fn alloc_global(units: &[u16]) -> Option<HGLOBAL> {
    let bytes = units.len().checked_mul(size_of::<u16>())?;
    // SAFETY: Byte count is non-zero (always includes terminator) and checked above.
    let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }.ok()?;
    let ptr = unsafe { GlobalLock(hglobal) } as *mut u16;
    if ptr.is_null() {
        free_global(hglobal);
        return None;
    }
    // SAFETY: `ptr` is a valid writable buffer for `units.len()` UTF-16 units.
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
        let _ = GlobalUnlock(hglobal);
    }
    Some(hglobal)
}

fn free_global(hglobal: HGLOBAL) {
    // SAFETY: `hglobal` is an owned global block that was not published.
    unsafe {
        let _ = GlobalFree(hglobal);
    }
}

/// Converts line endings to CRLF and appends a UTF-16 NUL terminator.
fn normalize_crlf(text: &str) -> Vec<u16> {
    let normalized = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    normalized
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests;
