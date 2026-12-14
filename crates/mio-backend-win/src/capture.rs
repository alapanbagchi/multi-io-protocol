//! Native Windows window and display-region PNG capture.

use mio_core::BackendError;
use mio_proto::{CaptureFrame, Region};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{BitBlt, SRCCOPY};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PW_RENDERFULLCONTENT};

mod encode;
mod gdi;

use gdi::{DibSurface, ScreenDc};

/// Captures a specific window into a PNG frame, falling back to desktop BitBlt.
pub(crate) fn capture_window_png(hwnd: HWND, max_width: u32) -> Result<CaptureFrame, BackendError> {
    let mut rect = RECT::default();
    // SAFETY: `hwnd` is a live window handle and `rect` is a valid output local.
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|err| BackendError::Fault(format!("GetWindowRect failed: {err}")))?;
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width <= 0 || height <= 0 {
        return Err(BackendError::Fault("window has empty bounds".to_owned()));
    }

    let screen = ScreenDc::new()?;
    let surface = DibSurface::create(screen.raw(), width, height)?;
    // SAFETY: `surface` owns a compatible 32-bit DIB DC of `width` by `height`.
    let rendered = unsafe {
        PrintWindow(
            hwnd,
            surface.hdc(),
            PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT),
        )
    }
    .as_bool();
    if !rendered {
        // SAFETY: both DCs are live for this call and destination matches surface.
        unsafe {
            BitBlt(
                surface.hdc(),
                0,
                0,
                width,
                height,
                screen.raw(),
                rect.left,
                rect.top,
                SRCCOPY,
            )
        }
        .map_err(|err| BackendError::Fault(format!("BitBlt window fallback failed: {err}")))?;
    }
    encode::encode_bgra(
        u32::try_from(width).unwrap_or(0),
        u32::try_from(height).unwrap_or(0),
        surface.pixels(),
        max_width,
    )
}

/// Captures a display region into a PNG frame via desktop DC BitBlt.
///
/// Windows automatically excludes `WDA_EXCLUDEFROMCAPTURE` overlay windows.
pub(crate) fn capture_region_png(
    regions: &[Region],
    region_id: u32,
    max_width: u32,
) -> Result<CaptureFrame, BackendError> {
    let region = select_region(regions, region_id)
        .ok_or_else(|| BackendError::NotFound(format!("region {region_id}")))?;
    let width = physical_extent(region.width, region.scale_x_fp16);
    let height = physical_extent(region.height, region.scale_y_fp16);
    if width <= 0 || height <= 0 {
        return Err(BackendError::Fault("region has empty bounds".to_owned()));
    }

    let screen = ScreenDc::new()?;
    let surface = DibSurface::create(screen.raw(), width, height)?;
    // SAFETY: both DCs are live and the source rectangle is the monitor rect.
    unsafe {
        BitBlt(
            surface.hdc(),
            0,
            0,
            width,
            height,
            screen.raw(),
            region.x,
            region.y,
            SRCCOPY,
        )
    }
    .map_err(|err| BackendError::Fault(format!("BitBlt region capture failed: {err}")))?;
    encode::encode_bgra(
        u32::try_from(width).unwrap_or(0),
        u32::try_from(height).unwrap_or(0),
        surface.pixels(),
        max_width,
    )
}

fn select_region(regions: &[Region], region_id: u32) -> Option<&Region> {
    if region_id != 0 {
        return regions.iter().find(|region| region.region_id == region_id);
    }
    regions
        .iter()
        .find(|region| region.flags & mio_proto::REGION_FLAG_PRIMARY != 0)
        .or_else(|| regions.first())
}

fn physical_extent(logical: u32, scale_fp16: u32) -> i32 {
    let scale = if scale_fp16 == 0 {
        1.0
    } else {
        f64::from(scale_fp16) / 65_536.0
    };
    let extent = (f64::from(logical) * scale)
        .round()
        .clamp(1.0, f64::from(i32::MAX));
    extent as i32
}
