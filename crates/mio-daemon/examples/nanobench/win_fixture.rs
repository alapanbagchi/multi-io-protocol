//! Lightweight Win32 target window with message-arrival timing hooks.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, ShowWindow, ES_AUTOHSCROLL, HMENU, MSG, SW_SHOWNOACTIVATE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_MOUSEMOVE, WNDCLASSEXW, WNDCLASS_STYLES, WS_BORDER,
    WS_CHILD, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

#[derive(Debug, Default)]
pub(crate) struct ArrivalTracker {
    pub move_count: AtomicU64,
}

static TRACKERS: OnceLock<Mutex<HashMap<u64, Arc<ArrivalTracker>>>> = OnceLock::new();

fn trackers() -> &'static Mutex<HashMap<u64, Arc<ArrivalTracker>>> {
    TRACKERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// RAII Win32 window on a dedicated message-loop thread for benchmarking.
#[derive(Debug)]
pub(crate) struct BenchWindow {
    pub hwnd: u64,
    pub edit_hwnd: u64,
    pub tracker: Arc<ArrivalTracker>,
    thread: Option<JoinHandle<()>>,
}

impl BenchWindow {
    pub(crate) fn spawn(title: &str, x: i32, y: i32) -> Self {
        let (tx, rx) = mpsc::channel::<(u64, u64)>();
        let tracker = Arc::new(ArrivalTracker::default());
        let tracker_clone = Arc::clone(&tracker);
        let title_owned = title.to_owned();
        let thread = thread::spawn(move || {
            let (hwnd, edit) = create_window(&title_owned, x, y, tracker_clone);
            let _ = tx.send((hwnd_u64(hwnd), hwnd_u64(edit)));
            let mut msg = MSG::default();
            loop {
                // SAFETY: `msg` is a valid out buffer on this window's owning thread.
                let res = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
                if res.0 <= 0 {
                    break;
                }
                // SAFETY: `msg` was populated by GetMessageW above.
                unsafe { DispatchMessageW(&msg) };
            }
        });
        let (hwnd, edit_hwnd) = rx.recv().expect("bench window spawn");
        Self {
            hwnd,
            edit_hwnd,
            tracker,
            thread: Some(thread),
        }
    }

    pub(crate) fn raw_hwnd(&self) -> HWND {
        HWND(self.hwnd as usize as *mut c_void)
    }

    pub(crate) fn raw_edit_hwnd(&self) -> HWND {
        HWND(self.edit_hwnd as usize as *mut c_void)
    }
}

impl Drop for BenchWindow {
    fn drop(&mut self) {
        // SAFETY: `self.hwnd` is our owned bench window.
        let _ = unsafe { PostMessageW(self.raw_hwnd(), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn create_window(title: &str, x: i32, y: i32, tracker: Arc<ArrivalTracker>) -> (HWND, HWND) {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let cls = wide(&format!("MioNanoBenchClass{id}"));
    let title_w = wide(title);
    let edit_cls = wide("EDIT");
    // SAFETY: Queries module handle for the current process.
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }.expect("GetModuleHandleW");
    let instance = HINSTANCE(module.0);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance,
        lpszClassName: PCWSTR::from_raw(cls.as_ptr()),
        ..Default::default()
    };
    // SAFETY: `wc` and `cls` stay alive across RegisterClassExW.
    assert_ne!(unsafe { RegisterClassExW(&wc) }, 0, "RegisterClassExW");
    // SAFETY: All pointers are valid null-terminated UTF-16 buffers.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            PCWSTR::from_raw(cls.as_ptr()),
            PCWSTR::from_raw(title_w.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            320,
            220,
            None::<&HWND>,
            None::<&HMENU>,
            instance,
            None,
        )
    }
    .expect("CreateWindowExW");
    trackers().lock().unwrap().insert(hwnd_u64(hwnd), tracker);
    let edit_style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    // SAFETY: `hwnd` is live and `edit_cls` is valid.
    let edit = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR::from_raw(edit_cls.as_ptr()),
            PCWSTR::null(),
            edit_style,
            10,
            10,
            280,
            36,
            Some(&hwnd),
            None::<&HMENU>,
            instance,
            None,
        )
    }
    .expect("CreateWindowExW EDIT");
    // SAFETY: `hwnd` is our newly created top-level window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    (hwnd, edit)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        if let Some(t) = trackers().lock().unwrap().get(&hwnd_u64(hwnd)) {
            t.move_count.fetch_add(1, Ordering::Release);
        }
    } else if msg == WM_CLOSE {
        trackers().lock().unwrap().remove(&hwnd_u64(hwnd));
        // SAFETY: `hwnd` is owned by this thread.
        unsafe {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
        return LRESULT(0);
    }
    // SAFETY: Default window procedure for unhandled messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn hwnd_u64(hwnd: HWND) -> u64 {
    hwnd.0 as usize as u64
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
