//! Image-to-desktop coordinate mapping helpers.

use anyhow::{bail, Result};
use mio_proto::Region;

use super::{desktop_to_region, SourceBounds};

/// Maps capture-image pixel coordinates back into desktop pixels.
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

/// Finds the region containing the center (or origin) of desktop bounds.
#[must_use]
pub fn containing_region_id(regions: &[Region], bounds: &SourceBounds) -> Option<u32> {
    let center_x = bounds.x as f32 + bounds.width as f32 / 2.0;
    let center_y = bounds.y as f32 + bounds.height as f32 / 2.0;
    desktop_to_region(regions, center_x, center_y)
        .or_else(|_| desktop_to_region(regions, bounds.x as f32, bounds.y as f32))
        .ok()
        .map(|point| point.region_id)
}

/// Computes image-pixel-per-desktop-pixel scale factors for both axes.
#[must_use]
pub fn capture_scales(sx: u32, sy: u32, fw: u32, fh: u32) -> (f32, f32) {
    let scale_x = if fw == 0 { 1.0 } else { sx as f32 / fw as f32 };
    let scale_y = if fh == 0 { 1.0 } else { sy as f32 / fh as f32 };
    (scale_x, scale_y)
}
