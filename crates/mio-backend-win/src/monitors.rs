//! Monitor enumeration and logical/physical coordinate conversions.

#![cfg(windows)]

use mio_proto::{Region, REGION_FLAG_CAPTURE_AVAILABLE, REGION_FLAG_PRIMARY};
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Fixed-point scale representing 1.0 (96 DPI baseline).
const FP_ONE: u32 = 65_536;
/// Assumed refresh rate when Windows does not report one through GDI.
const DEFAULT_REFRESH_MHZ: u32 = 60_000;

/// Enables Per-Monitor-V2 DPI awareness for the current process.
///
/// Returns `true` when awareness was applied and `false` if it was already
/// set or is unsupported, never panicking.
#[must_use]
pub fn enable_per_monitor_dpi_awareness() -> bool {
    // SAFETY: The context constant is documented and the call has no pointers.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() }
}

/// Enumerates active monitors as protocol regions in virtual-desktop space.
///
/// The primary monitor is assigned `region_id = 1`. Region origins are the
/// monitor's virtual-desktop pixel origin, while region dimensions are stored
/// in logical pixels using the monitor's effective DPI scale.
#[must_use]
pub fn enumerate_regions() -> Vec<Region> {
    let mut collected: Vec<Region> = Vec::new();
    let lparam = LPARAM((&raw mut collected) as isize);
    // SAFETY: `monitor_callback` only dereferences the pointer passed through
    // `lparam` for the duration of this call.
    let _ = unsafe { EnumDisplayMonitors(HDC::default(), None, Some(monitor_callback), lparam) };
    collected.sort_by_key(|region| {
        let is_primary = u32::from(region.flags & REGION_FLAG_PRIMARY == 0);
        (is_primary, region.x, region.y)
    });
    for (index, region) in collected.iter_mut().enumerate() {
        region.region_id = u32::try_from(index + 1).unwrap_or(u32::MAX);
    }
    collected
}

unsafe extern "system" fn monitor_callback(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let collected = lparam.0 as *mut Vec<Region>;
    if collected.is_null() {
        return BOOL(1);
    }
    // SAFETY: The pointer came from `enumerate_regions` and outlives this call.
    let regions = unsafe { &mut *collected };
    if let Some(region) = describe_monitor(monitor) {
        regions.push(region);
    }
    BOOL(1)
}

fn describe_monitor(monitor: HMONITOR) -> Option<Region> {
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: u32::try_from(core::mem::size_of::<MONITORINFOEXW>()).ok()?,
            ..Default::default()
        },
        szDevice: [0; 32],
    };
    // SAFETY: `info` is a valid, properly sized MONITORINFOEXW whose prefix is
    // a MONITORINFO, and `monitor` is supplied by EnumDisplayMonitors.
    let ok = unsafe { GetMonitorInfoW(monitor, (&raw mut info.monitorInfo).cast::<MONITORINFO>()) };
    if !ok.as_bool() {
        return None;
    }

    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    // SAFETY: Output pointers are valid stack locals; failures keep 96 DPI.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let dpi_x = dpi_x.max(1);
    let dpi_y = dpi_y.max(1);
    let scale_x_fp16 = u32::try_from((u64::from(dpi_x) * u64::from(FP_ONE)) / 96).ok()?;
    let scale_y_fp16 = u32::try_from((u64::from(dpi_y) * u64::from(FP_ONE)) / 96).ok()?;

    let rc = info.monitorInfo.rcMonitor;
    let physical_width = (rc.right - rc.left).max(0);
    let physical_height = (rc.bottom - rc.top).max(0);
    let logical_width = ((u64::from(physical_width as u32) * 96) / u64::from(dpi_x)).max(1);
    let logical_height = ((u64::from(physical_height as u32) * 96) / u64::from(dpi_y)).max(1);

    let name_units: Vec<u16> = info
        .szDevice
        .iter()
        .copied()
        .take_while(|unit| *unit != 0)
        .collect();
    let name = String::from_utf16_lossy(&name_units);
    let flags = if info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 {
        REGION_FLAG_PRIMARY | REGION_FLAG_CAPTURE_AVAILABLE
    } else {
        REGION_FLAG_CAPTURE_AVAILABLE
    };

    Some(Region {
        region_id: 0,
        x: rc.left,
        y: rc.top,
        width: u32::try_from(logical_width).unwrap_or(u32::MAX),
        height: u32::try_from(logical_height).unwrap_or(u32::MAX),
        scale_x_fp16,
        scale_y_fp16,
        refresh_mhz: DEFAULT_REFRESH_MHZ,
        flags,
        name,
    })
}

fn scale_axis(fp16: u32) -> f32 {
    if fp16 == 0 {
        1.0
    } else {
        fp16 as f32 / FP_ONE as f32
    }
}

/// Converts logical region coordinates into physical virtual-desktop pixels.
#[must_use]
pub fn region_to_physical(
    regions: &[Region],
    region_id: u32,
    x: f32,
    y: f32,
) -> Option<(i32, i32)> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let region = regions.iter().find(|r| r.region_id == region_id)?;
    let sx = scale_axis(region.scale_x_fp16);
    let sy = scale_axis(region.scale_y_fp16);
    let px = region.x + (x * sx).round() as i32;
    let py = region.y + (y * sy).round() as i32;
    Some((px, py))
}

/// Converts physical virtual-desktop pixels into logical region coordinates.
#[must_use]
pub fn physical_to_region(regions: &[Region], px: i32, py: i32) -> Option<(u32, f32, f32)> {
    for region in regions {
        let sx = scale_axis(region.scale_x_fp16);
        let sy = scale_axis(region.scale_y_fp16);
        let phys_w = (region.width as f32 * sx).round() as i32;
        let phys_h = (region.height as f32 * sy).round() as i32;
        let right = region.x.saturating_add(phys_w);
        let bottom = region.y.saturating_add(phys_h);
        if px >= region.x && px < right && py >= region.y && py < bottom {
            let lx = (px - region.x) as f32 / sx;
            let ly = (py - region.y) as f32 / sy;
            return Some((region.region_id, lx, ly));
        }
    }
    None
}

/// Converts physical virtual-desktop pixels into the `0..=65535` normalized
/// absolute coordinate space used by `SendInput` and tablet-style pointers.
#[must_use]
pub fn physical_to_normalized(px: i32, py: i32) -> (i32, i32) {
    // SAFETY: GetSystemMetrics takes only a documented constant index and has
    // no pointer arguments or preconditions.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let (vw, vh) = if vw > 1 && vh > 1 {
        (vw, vh)
    } else {
        // SAFETY: Same as above; fall back to primary display dimensions.
        unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN).max(1),
                GetSystemMetrics(SM_CYSCREEN).max(1),
            )
        }
    };
    let norm = |value: i32, origin: i32, extent: i32| -> i32 {
        if extent <= 1 {
            return 0;
        }
        let rel = i64::from(value) - i64::from(origin);
        let span = i64::from(extent - 1);
        let scaled = (rel * 65_535) / span;
        scaled.clamp(0, 65_535) as i32
    };
    (norm(px, vx, vw), norm(py, vy, vh))
}
