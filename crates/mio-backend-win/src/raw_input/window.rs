//! Message-only window, Raw Input registration, and WndProc handling.

use std::mem::size_of;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;

use mio_core::BackendError;
use tokio::sync::mpsc::UnboundedSender;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_PAUSE,
};
use windows::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PostQuitMessage, RegisterClassExW, SetWindowLongPtrW, TranslateMessage,
    GWLP_USERDATA, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_HOTKEY, WM_INPUT, WNDCLASSEXW, WNDCLASS_STYLES,
};

use super::input::{
    handle_raw_input, is_hotkey_message, send_display_topology_changed, send_emergency_stop,
};
use super::HumanWatcherEvent;
use crate::raii::hwnd_to_u64;

const HOTKEY_ID: i32 = 0x4D49;

pub(super) struct WatcherContext {
    pub(super) last_human_input_ns: Arc<AtomicU64>,
    pub(super) events: UnboundedSender<HumanWatcherEvent>,
}

pub(super) fn run_watcher(
    last_human_input_ns: Arc<AtomicU64>,
    events: UnboundedSender<HumanWatcherEvent>,
    hwnd_slot: Arc<AtomicU64>,
    init_tx: SyncSender<Result<(), BackendError>>,
) {
    match setup_watcher(last_human_input_ns, events) {
        Ok((hwnd, context)) => {
            hwnd_slot.store(hwnd_to_u64(hwnd), Ordering::Release);
            let _ = init_tx.send(Ok(()));
            run_message_loop();
            // SAFETY: The window is still alive and owned by this thread.
            unsafe {
                let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
                let _ = DestroyWindow(hwnd);
                drop(Box::from_raw(context));
            }
        }
        Err(err) => drop(init_tx.send(Err(err))),
    }
}

fn setup_watcher(
    last_human_input_ns: Arc<AtomicU64>,
    events: UnboundedSender<HumanWatcherEvent>,
) -> Result<(HWND, *mut WatcherContext), BackendError> {
    static NEXT_CLASS: AtomicU32 = AtomicU32::new(1);
    let class_id = NEXT_CLASS.fetch_add(1, Ordering::Relaxed);
    let class_name: Vec<u16> = format!("MioHumanWatcher{class_id}\0")
        .encode_utf16()
        .collect();

    // SAFETY: Requesting the module handle for the current executable.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.unwrap_or_default();
    let instance = HINSTANCE(module.0);
    let window_class = WNDCLASSEXW {
        cbSize: u32::try_from(core::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0),
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(watcher_wnd_proc),
        hInstance: instance,
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `window_class` and its class-name buffer are valid for this call.
    if unsafe { RegisterClassExW(&window_class) } == 0 {
        return Err(BackendError::Fault("RegisterClassExW failed".into()));
    }

    // SAFETY: All pointers refer to valid local buffers for the duration of the call.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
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
    .map_err(|err| BackendError::Fault(format!("CreateWindowExW failed: {err}")))?;

    let context = Box::into_raw(Box::new(WatcherContext {
        last_human_input_ns,
        events,
    }));
    // SAFETY: `context` lives until the message loop ends on this thread.
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, context as isize) };

    let devices = [raw_device(0x02, hwnd), raw_device(0x06, hwnd)];
    // SAFETY: `devices` is a valid slice of two RAWINPUTDEVICE entries.
    let registered = unsafe {
        RegisterRawInputDevices(
            &devices,
            u32::try_from(size_of::<RAWINPUTDEVICE>()).unwrap_or(0),
        )
    };
    if let Err(err) = registered {
        // SAFETY: Undo the window and context created above on failure.
        unsafe {
            let _ = DestroyWindow(hwnd);
            drop(Box::from_raw(context));
        }
        return Err(BackendError::Fault(format!(
            "RegisterRawInputDevices: {err}"
        )));
    }

    // SAFETY: `hwnd` is a valid message-only window; another watcher may own the hotkey.
    if let Err(err) = unsafe {
        RegisterHotKey(
            hwnd,
            HOTKEY_ID,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            u32::from(VK_PAUSE.0),
        )
    } {
        tracing::warn!(error = %err, "failed to register Ctrl+Alt+Pause hotkey");
    }

    Ok((hwnd, context))
}

fn raw_device(usage: u16, hwnd: HWND) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: usage,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    }
}

fn run_message_loop() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out buffer and this thread owns its message queue.
    loop {
        let result = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
        if result.0 <= 0 {
            break;
        }
        // SAFETY: `msg` was populated by GetMessageW.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn watcher_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLOSE {
        // SAFETY: Posting WM_QUIT on this window's thread terminates GetMessageW.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    let is_watched =
        msg == WM_INPUT || msg == WM_HOTKEY || msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED;
    if is_watched {
        // SAFETY: `hwnd` is our window and GWLP_USERDATA either points to the
        // live WatcherContext or is null.
        let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WatcherContext;
        if let Some(context) = unsafe { raw.as_ref() } {
            match msg {
                WM_INPUT => handle_raw_input(context, lparam),
                WM_HOTKEY if is_hotkey_message(wparam) => send_emergency_stop(context),
                WM_DISPLAYCHANGE | WM_DPICHANGED => send_display_topology_changed(context),
                _ => {}
            }
        }
    }
    // SAFETY: Default message handling for all other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
