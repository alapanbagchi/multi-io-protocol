//! Message-only Win32 window and message loop backing [`super::SystemTray`].

use std::mem::size_of;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_MODIFY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, LoadIconW, PostQuitMessage, RegisterClassExW, SetWindowLongPtrW,
    TranslateMessage, GWLP_USERDATA, HICON, HWND_MESSAGE, IDI_APPLICATION, MSG, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_RBUTTONUP, WNDCLASSEXW,
};

use super::menu::{hwnd_to_u64, notify_data, show_popup_menu, WM_TRAY_ICON, WM_TRAY_REFRESH};
use super::TrayCommand;

struct TrayContext {
    events: UnboundedSender<TrayCommand>,
    active_seats: Arc<AtomicU32>,
    icon: HICON,
}

pub(super) fn run_tray(
    events: UnboundedSender<TrayCommand>,
    active_seats: Arc<AtomicU32>,
    hwnd_slot: Arc<AtomicU64>,
    init_tx: SyncSender<Result<(), String>>,
) {
    match setup_tray(events, active_seats) {
        Ok((hwnd, context)) => {
            hwnd_slot.store(hwnd_to_u64(hwnd), Ordering::Release);
            let _ = init_tx.send(Ok(()));
            run_message_loop();
            // SAFETY: `hwnd` and `context` are owned exclusively by this thread.
            unsafe {
                let _ = DestroyWindow(hwnd);
                drop(Box::from_raw(context));
            }
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
        }
    }
}

fn setup_tray(
    events: UnboundedSender<TrayCommand>,
    active_seats: Arc<AtomicU32>,
) -> Result<(HWND, *mut TrayContext), String> {
    static NEXT_CLASS: AtomicU32 = AtomicU32::new(1);
    let class_id = NEXT_CLASS.fetch_add(1, Ordering::Relaxed);
    let name: Vec<u16> = format!("MioDaemonTrayWindow{class_id}\0")
        .encode_utf16()
        .collect();
    // SAFETY: Standard shared application icon and module handle lookups.
    let (module, icon) = unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?;
        let icon = LoadIconW(None, IDI_APPLICATION).map_err(|e| e.to_string())?;
        (module, icon)
    };
    let instance = HINSTANCE(module.0);
    let window_class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(tray_wnd_proc),
        hInstance: instance,
        lpszClassName: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `window_class` and its name buffer are valid for this call.
    if unsafe { RegisterClassExW(&window_class) } == 0 {
        return Err("RegisterClassExW failed".into());
    }
    // SAFETY: All pointers reference valid buffers for the duration of the call.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(name.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            instance,
            None,
        )
    }
    .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
    let context = Box::into_raw(Box::new(TrayContext {
        events,
        active_seats,
        icon,
    }));
    // SAFETY: `context` lives until the tray message loop terminates.
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, context as isize) };
    let tip = "MIO Daemon — 0 active seats";
    let data = notify_data(hwnd, icon, NIF_MESSAGE | NIF_ICON | NIF_TIP, tip);
    // SAFETY: `hwnd` is valid and `data` is fully initialized.
    if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
        // SAFETY: Undo the window and context allocations created above.
        unsafe {
            let _ = DestroyWindow(hwnd);
            drop(Box::from_raw(context));
        }
        return Err("Shell_NotifyIconW(NIM_ADD) failed".to_owned());
    }
    Ok((hwnd, context))
}

fn run_message_loop() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is valid for this thread's message queue.
    loop {
        if unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.0 <= 0 {
            break;
        }
        // SAFETY: `msg` was populated by GetMessageW on this thread.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLOSE {
        // SAFETY: Ends this tray thread's message loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: GWLP_USERDATA is either null or our live TrayContext pointer.
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const TrayContext;
    if let Some(context) = unsafe { raw.as_ref() } {
        if msg == WM_TRAY_ICON && (lparam.0 as u32 & 0xFFFF) == WM_RBUTTONUP {
            // SAFETY: `hwnd` is our live tray window.
            if let Some(cmd) = unsafe { show_popup_menu(hwnd) } {
                let _ = context.events.send(cmd);
            }
            return LRESULT(0);
        }
        if msg == WM_TRAY_REFRESH {
            let count = context.active_seats.load(Ordering::Acquire);
            let tip = format!("MIO Daemon — {count} active seats");
            let data = notify_data(hwnd, context.icon, NIF_TIP, &tip);
            // SAFETY: `hwnd` is our window and `data` is initialized.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
            return LRESULT(0);
        }
    }
    // SAFETY: Default handling for remaining window messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
