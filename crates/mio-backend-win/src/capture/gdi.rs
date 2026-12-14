//! Minimal RAII GDI guards for off-screen 32-bit DIB capture surfaces.

use mio_core::BackendError;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;

pub(super) struct ScreenDc {
    hwnd: HWND,
    dc: HDC,
}

impl ScreenDc {
    pub(super) fn new() -> Result<Self, BackendError> {
        // SAFETY: GetDesktopWindow has no preconditions.
        let hwnd = unsafe { GetDesktopWindow() };
        // SAFETY: GetDC returns a DC that is released in Drop.
        let dc = unsafe { GetDC(hwnd) };
        if dc.is_invalid() {
            return Err(BackendError::Fault("GetDC failed".to_owned()));
        }
        Ok(Self { hwnd, dc })
    }

    pub(super) fn raw(&self) -> HDC {
        self.dc
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        if !self.dc.is_invalid() {
            // SAFETY: paired with the successful GetDC in ScreenDc::new.
            unsafe {
                let _ = ReleaseDC(self.hwnd, self.dc);
            }
        }
    }
}

pub(super) struct DibSurface {
    hdc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl DibSurface {
    pub(super) fn create(screen: HDC, width: i32, height: i32) -> Result<Self, BackendError> {
        // SAFETY: `screen` is a live device context owned by ScreenDc.
        let hdc = unsafe { CreateCompatibleDC(screen) };
        if hdc.is_invalid() {
            return Err(BackendError::Fault("CreateCompatibleDC failed".to_owned()));
        }
        let mut surface = Self {
            hdc,
            bitmap: HBITMAP::default(),
            previous: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
        };
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `bmi` describes a top-down 32-bit BGRA DIB of valid size.
        let bitmap = unsafe {
            CreateDIBSection(
                screen,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                HANDLE::default(),
                0,
            )
        }
        .map_err(|err| BackendError::Fault(format!("CreateDIBSection failed: {err}")))?;
        surface.bitmap = bitmap;
        if bits.is_null() {
            return Err(BackendError::Fault(
                "CreateDIBSection returned null bits".to_owned(),
            ));
        }
        // SAFETY: selects the owned DIB into the owned memory DC.
        let previous = unsafe { SelectObject(hdc, bitmap) };
        if previous.is_invalid() {
            return Err(BackendError::Fault("SelectObject failed".to_owned()));
        }
        surface.previous = previous;
        surface.bits = bits.cast::<u8>();
        Ok(surface)
    }

    pub(super) fn hdc(&self) -> HDC {
        self.hdc
    }

    pub(super) fn pixels(&self) -> &[u8] {
        let len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        // SAFETY: `bits` points to `width * height * 4` bytes in the live DIB.
        unsafe { std::slice::from_raw_parts(self.bits, len) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        if !self.previous.is_invalid() {
            // SAFETY: restores the original object before deleting the bitmap.
            unsafe {
                let _ = SelectObject(self.hdc, self.previous);
            }
        }
        if !self.bitmap.is_invalid() {
            // SAFETY: `bitmap` was created by CreateDIBSection and owned here.
            unsafe {
                let _ = DeleteObject(self.bitmap);
            }
        }
        if !self.hdc.is_invalid() {
            // SAFETY: `hdc` was created by CreateCompatibleDC and owned here.
            unsafe {
                let _ = DeleteDC(self.hdc);
            }
        }
    }
}
