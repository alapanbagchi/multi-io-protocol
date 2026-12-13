//! RAII wrapper around the borderless, click-through virtual-desktop overlay window.

use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, KillTimer, RegisterClassExW,
    SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, HTTRANSPARENT, HWND_TOPMOST,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_NCHITTEST, WNDCLASSEXW,
    WNDCLASS_STYLES, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::error::OverlayError;

const CLASS_NAME: &[u16] = &[
    0x4D, 0x49, 0x4F, 0x4F, 0x76, 0x65, 0x72, 0x6C, 0x61, 0x79, 0x43, 0x6C, 0x61, 0x73, 0x73, 0,
];
const WINDOW_TITLE: &[u16] = &[
    0x4D, 0x49, 0x4F, 0x20, 0x4F, 0x76, 0x65, 0x72, 0x6C, 0x61, 0x79, 0,
];
const TIMER_ID: usize = 1;
const FRAME_INTERVAL_MS: u32 = 16;

/// Borderless, click-through, topmost overlay window spanning the virtual desktop.
#[derive(Debug)]
pub(super) struct OverlayWindow {
    hwnd: HWND,
    width: u32,
    height: u32,
    origin_x: f32,
    origin_y: f32,
    capture_excluded: bool,
    last_exclusion_request: Option<bool>,
}

impl OverlayWindow {
    /// Creates the overlay window on the calling thread.
    pub(super) fn create() -> Result<Self, OverlayError> {
        let origin_x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let origin_y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
        let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);

        let module = unsafe { GetModuleHandleW(None) }
            .map_err(|e| OverlayError::Window(format!("GetModuleHandleW failed: {e}")))?;
        let hinstance: HINSTANCE = module.into();
        let class_name = PCWSTR::from_raw(CLASS_NAME.as_ptr());

        let wnd_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };
        // A zero atom can also mean the class already exists; CreateWindowExW
        // below reports the definitive error in that case.
        let _ = unsafe { RegisterClassExW(&wnd_class) };

        // DirectComposition presents a premultiplied-alpha swapchain directly to DWM via
        // WS_EX_NOREDIRECTIONBITMAP (no bare WS_EX_LAYERED which defaults alpha to 0).
        // WS_EX_TRANSPARENT plus WM_NCHITTEST -> HTTRANSPARENT keeps the window click-through.
        let base = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let ex_style = base | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                PCWSTR::from_raw(WINDOW_TITLE.as_ptr()),
                WS_POPUP,
                origin_x,
                origin_y,
                width,
                height,
                None::<&HWND>,
                None::<&windows::Win32::UI::WindowsAndMessaging::HMENU>,
                hinstance,
                None,
            )
        }
        .map_err(|e| OverlayError::Window(format!("CreateWindowExW failed: {e}")))?;

        let window = Self {
            hwnd,
            width: width as u32,
            height: height as u32,
            origin_x: origin_x as f32,
            origin_y: origin_y as f32,
            capture_excluded: false,
            last_exclusion_request: None,
        };
        if unsafe { SetTimer(hwnd, TIMER_ID, FRAME_INTERVAL_MS, None) } == 0 {
            return Err(OverlayError::Window("SetTimer failed".into()));
        }
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                origin_x,
                origin_y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .map_err(|e| OverlayError::Window(format!("SetWindowPos failed: {e}")))?;
        Ok(window)
    }

    pub(super) fn width(&self) -> u32 {
        self.width
    }

    pub(super) fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub(super) fn height(&self) -> u32 {
        self.height
    }

    pub(super) fn origin_x(&self) -> f32 {
        self.origin_x
    }

    pub(super) fn origin_y(&self) -> f32 {
        self.origin_y
    }

    /// Refreshes virtual-desktop bounds and repositions the overlay if they changed.
    pub(super) fn sync_virtual_desktop_bounds(&mut self) -> bool {
        let origin_x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let origin_y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1) as u32;
        let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1) as u32;
        if origin_x as f32 == self.origin_x
            && origin_y as f32 == self.origin_y
            && width == self.width
            && height == self.height
        {
            return false;
        }
        self.origin_x = origin_x as f32;
        self.origin_y = origin_y as f32;
        self.width = width;
        self.height = height;
        if let Err(error) = unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                origin_x,
                origin_y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        } {
            tracing::warn!(%error, "SetWindowPos failed while syncing virtual desktop bounds");
        }
        true
    }

    /// Returns whether the window is currently excluded from screen capture.
    ///
    /// Applies capture exclusion via `SetWindowDisplayAffinity`, degrading gracefully
    /// on Windows builds older than 10 version 2004.
    pub(super) fn apply_capture_exclusion(&mut self, exclude: bool) -> bool {
        if self.last_exclusion_request == Some(exclude) {
            return self.capture_excluded;
        }
        self.last_exclusion_request = Some(exclude);
        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        match unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) } {
            Ok(()) => {
                self.capture_excluded = exclude;
            }
            Err(error) => {
                self.capture_excluded = false;
                if exclude {
                    tracing::warn!(
                        %error,
                        "SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) unsupported; \
                         overlay will remain visible to capture"
                    );
                }
            }
        }
        self.capture_excluded
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ID);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
