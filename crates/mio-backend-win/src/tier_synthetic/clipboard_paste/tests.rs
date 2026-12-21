use super::*;
use std::sync::mpsc;
use std::thread;

use crate::raii::{hwnd_to_u64, u64_to_hwnd};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, LRESULT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SendMessageW, TranslateMessage, ES_AUTOVSCROLL,
    ES_MULTILINE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_GETTEXT, WNDCLASSEXW, WS_CHILD,
    WS_POPUP, WS_VISIBLE,
};

const SENTINEL: &str = "HUMAN_CLIPBOARD_KEEP";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn utf16_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_clipboard_retrying() {
    for _ in 0..20 {
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("clipboard stayed busy");
}

fn set_clipboard_sentinel() {
    open_clipboard_retrying();
    let units = normalize_crlf(SENTINEL);
    let hglobal = alloc_global(&units).expect("alloc_global");
    unsafe {
        EmptyClipboard().expect("EmptyClipboard");
        SetClipboardData(CF_UNICODETEXT_FORMAT, HANDLE(hglobal.0)).expect("SetClipboardData");
        CloseClipboard().expect("CloseClipboard");
    }
}

fn clipboard_text() -> String {
    open_clipboard_retrying();
    let units = read_clipboard_text().unwrap_or_default();
    unsafe { CloseClipboard().expect("CloseClipboard") };
    String::from_utf16_lossy(&units)
}

fn edit_text(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 2048];
    // SAFETY: `buf` is writable and `hwnd` is a live EDIT control.
    let params = (WPARAM(buf.len()), LPARAM(buf.as_mut_ptr() as isize));
    unsafe { SendMessageW(hwnd, WM_GETTEXT, params.0, params.1) };
    let len = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[test]
fn normalize_crlf_handles_all_line_endings() {
    assert_eq!(normalize_crlf("a\nb"), utf16_null("a\r\nb"));
    assert_eq!(normalize_crlf("a\r\nb"), utf16_null("a\r\nb"));
    assert_eq!(normalize_crlf("a\rb"), utf16_null("a\r\nb"));
    assert_eq!(normalize_crlf("plain"), utf16_null("plain"));
}

fn spawn_edit() -> (u64, u64, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let pump = thread::spawn(move || {
        let class_name = wide("MioClipboardPasteTest\0");
        let edit_class = wide("EDIT\0");
        let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.expect("module");
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSEXW {
            cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).expect("size"),
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: instance,
            lpszClassName: PCWSTR::from_raw(class_name.as_ptr()),
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassExW(&class) }, 0, "RegisterClassExW");
        let parent = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR::from_raw(class_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP | WS_VISIBLE,
                -2000,
                -2000,
                300,
                200,
                None::<&HWND>,
                None,
                instance,
                None,
            )
        }
        .expect("parent window");
        let flags = ES_MULTILINE | ES_AUTOVSCROLL;
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(flags as u32);
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR::from_raw(edit_class.as_ptr()),
                PCWSTR::null(),
                style,
                0,
                0,
                280,
                180,
                Some(&parent),
                None,
                instance,
                None,
            )
        }
        .expect("edit control");
        unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(edit);
        }
        tx.send((hwnd_to_u64(parent), hwnd_to_u64(edit)))
            .expect("handles");
        let mut msg = MSG::default();
        loop {
            if unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.0 <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        unsafe {
            let _ = DestroyWindow(edit);
            let _ = DestroyWindow(parent);
        }
    });
    let (parent, edit) = rx.recv().expect("window handles");
    (parent, edit, pump)
}

#[test]
fn clipboard_paste_preserves_human_clipboard_and_pastes_bulk_text() {
    set_clipboard_sentinel();
    let (parent, edit, pump) = spawn_edit();
    let parent = u64_to_hwnd(parent).expect("parent");
    let edit = u64_to_hwnd(edit).expect("edit");
    let line = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\n";
    let payload = line.repeat(5);
    assert!(payload.len() >= 300);
    assert!(try_clipboard_paste_to_hwnd(edit, &payload));
    assert_eq!(edit_text(edit), payload.replace('\n', "\r\n"));
    assert_eq!(clipboard_text(), SENTINEL);
    unsafe { PostMessageW(parent, WM_CLOSE, WPARAM(0), LPARAM(0)) }.expect("close");
    pump.join().expect("pump thread");
    assert_eq!(clipboard_text(), SENTINEL);
}

unsafe extern "system" fn test_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLOSE {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
