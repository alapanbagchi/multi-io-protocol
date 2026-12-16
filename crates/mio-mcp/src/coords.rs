//! Coordinate-space conversions between desktop, windows, regions, and images.

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    Region, WindowInfo, WorkspaceInfo, REGION_FLAG_PRIMARY, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::Value;

use crate::server::McpServer;
use crate::tools::{optional_str, optional_u32, optional_u32_value, optional_u64};

/// Fixed-point scale representing 1.0 (96 DPI baseline).
pub const FP_ONE: f32 = 65_536.0;

/// A pointer point resolved into region-local logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedPoint {
    /// Target region handle.
    pub region_id: u32,
    /// Logical X inside the region.
    pub x: f32,
    /// Logical Y inside the region.
    pub y: f32,
}

/// Desktop/source pixel bounds of a captured window or region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Returns the DPI scale factor for a 16.16 fixed-point value.
#[must_use]
pub fn scale_axis(fp16: u32) -> f32 {
    if fp16 == 0 {
        1.0
    } else {
        fp16 as f32 / FP_ONE
    }
}

#[must_use]
pub fn physical_extent(logical: u32, fp16: u32) -> u32 {
    let extent = f64::from(logical) * f64::from(scale_axis(fp16));
    extent.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

#[must_use]
pub fn region_bounds(region: &Region) -> SourceBounds {
    SourceBounds {
        x: region.x,
        y: region.y,
        width: physical_extent(region.width, region.scale_x_fp16),
        height: physical_extent(region.height, region.scale_y_fp16),
    }
}

#[must_use]
pub fn window_bounds(window: &WindowInfo) -> SourceBounds {
    SourceBounds {
        x: window.bounds.x,
        y: window.bounds.y,
        width: window.bounds.width,
        height: window.bounds.height,
    }
}

#[must_use]
pub fn select_region(regions: &[Region], region_id: u32) -> Option<&Region> {
    if region_id != 0 {
        return regions.iter().find(|region| region.region_id == region_id);
    }
    regions
        .iter()
        .find(|region| region.flags & REGION_FLAG_PRIMARY != 0)
        .or_else(|| regions.first())
}

#[must_use]
pub fn workspace_regions(workspaces: &[WorkspaceInfo], workspace_id: u32) -> &[Region] {
    workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == workspace_id)
        .map_or(&[], |workspace| workspace.regions.as_slice())
}

pub fn desktop_to_region(regions: &[Region], x: f32, y: f32) -> Result<ResolvedPoint> {
    if !x.is_finite() || !y.is_finite() {
        bail!("coordinates must be finite");
    }
    for region in regions {
        let bounds = region_bounds(region);
        let left = bounds.x as f32;
        let top = bounds.y as f32;
        let right = left + bounds.width as f32;
        let bottom = top + bounds.height as f32;
        if x >= left && x < right && y >= top && y < bottom {
            return Ok(ResolvedPoint {
                region_id: region.region_id,
                x: (x - left) / scale_axis(region.scale_x_fp16),
                y: (y - top) / scale_axis(region.scale_y_fp16),
            });
        }
    }
    bail!("desktop coordinates ({x}, {y}) are outside all workspace regions")
}

pub fn window_to_region(
    regions: &[Region],
    window: &WindowInfo,
    x: f32,
    y: f32,
) -> Result<ResolvedPoint> {
    desktop_to_region(
        regions,
        window.bounds.x as f32 + x,
        window.bounds.y as f32 + y,
    )
}

pub fn image_to_desktop(
    bounds: &SourceBounds,
    image_width: u32,
    image_height: u32,
    x: f32,
    y: f32,
) -> Result<(f32, f32)> {
    if image_width == 0 || image_height == 0 {
        bail!("image_width and image_height must be positive");
    }
    let (sx, sy) = capture_scales(bounds.width, bounds.height, image_width, image_height);
    Ok((bounds.x as f32 + x * sx, bounds.y as f32 + y * sy))
}

#[must_use]
pub fn containing_region_id(regions: &[Region], bounds: &SourceBounds) -> Option<u32> {
    let center_x = bounds.x as f32 + bounds.width as f32 / 2.0;
    let center_y = bounds.y as f32 + bounds.height as f32 / 2.0;
    desktop_to_region(regions, center_x, center_y)
        .or_else(|_| desktop_to_region(regions, bounds.x as f32, bounds.y as f32))
        .ok()
        .map(|point| point.region_id)
}

#[must_use]
pub fn capture_scales(sx: u32, sy: u32, fw: u32, fh: u32) -> (f32, f32) {
    let scale_x = if fw == 0 { 1.0 } else { sx as f32 / fw as f32 };
    let scale_y = if fh == 0 { 1.0 } else { sy as f32 / fh as f32 };
    (scale_x, scale_y)
}

pub(crate) fn resolve_pointer(
    server: &mut McpServer,
    args: &Value,
    x: f32,
    y: f32,
) -> Result<ResolvedPoint> {
    let space = optional_str(args, "coord_space")?.unwrap_or("region");
    let region_id_arg = optional_u32_value(args, "region_id")?;
    if space.eq_ignore_ascii_case("region") {
        return Ok(ResolvedPoint {
            region_id: region_id_arg.unwrap_or(1),
            x,
            y,
        });
    }
    if !space.eq_ignore_ascii_case("desktop")
        && !space.eq_ignore_ascii_case("window")
        && !space.eq_ignore_ascii_case("image")
    {
        bail!("invalid coord_space `{space}`; expected region, desktop, window, or image");
    }
    resolve_mapped_pointer(server, args, space, region_id_arg, x, y)
}

fn resolve_mapped_pointer(
    server: &mut McpServer,
    args: &Value,
    space: &str,
    region_id_arg: Option<u32>,
    x: f32,
    y: f32,
) -> Result<ResolvedPoint> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = optional_u64(args, "window_id")?.filter(|id| *id != 0);
    let workspaces = server.client()?.list_workspaces()?;
    let regions = workspace_regions(&workspaces, workspace_id);
    if regions.is_empty() {
        bail!("workspace {workspace_id} has no regions");
    }
    if space.eq_ignore_ascii_case("desktop") {
        return desktop_to_region(regions, x, y);
    }
    if space.eq_ignore_ascii_case("window") {
        let window_id = window_id
            .ok_or_else(|| anyhow!("coord_space=\"window\" requires a non-zero window_id"))?;
        let windows = server.client()?.list_windows(workspace_id)?;
        let window = find_window(&windows, window_id, workspace_id)?;
        return window_to_region(regions, window, x, y);
    }
    let image_width = optional_u32(args, "image_width", 0)?;
    let image_height = optional_u32(args, "image_height", 0)?;
    let (desktop_x, desktop_y) = if let Some(window_id) = window_id {
        let windows = server.client()?.list_windows(workspace_id)?;
        let window = find_window(&windows, window_id, workspace_id)?;
        image_to_desktop(&window_bounds(window), image_width, image_height, x, y)?
    } else {
        let requested = region_id_arg.unwrap_or(0);
        let region = select_region(regions, requested).ok_or_else(|| {
            anyhow!("region {requested} was not found in workspace {workspace_id}")
        })?;
        image_to_desktop(&region_bounds(region), image_width, image_height, x, y)?
    };
    desktop_to_region(regions, desktop_x, desktop_y)
}

fn find_window(windows: &[WindowInfo], window_id: u64, workspace_id: u32) -> Result<&WindowInfo> {
    windows
        .iter()
        .find(|window| window.window_id == window_id)
        .ok_or_else(|| anyhow!("window {window_id} was not found in workspace {workspace_id}"))
}
