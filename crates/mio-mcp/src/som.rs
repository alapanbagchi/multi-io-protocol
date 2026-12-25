//! Set-of-Mark annotator: draws numbered boxes and digit pills onto PNGs.

mod canvas;

use anyhow::Result;
use mio_proto::{Rect, UiElementInfo};

use crate::coords::SourceBounds;
use crate::image_ops;
use canvas::{map_bounds, Canvas, PALETTE};

/// Maximum number of marks placed on one annotated capture.
pub const MAX_MARKS: usize = 48;

/// Cached Set-of-Mark metadata for one annotated window capture.
#[derive(Debug, Clone)]
pub struct CachedMark {
    /// 1-based mark number drawn on the capture.
    pub mark_id: u32,
    /// Window this mark belongs to.
    pub window_id: u64,
    /// Accessible name of the marked element.
    pub name: String,
    /// UI Automation identifier of the marked element.
    pub automation_id: String,
    /// UI Automation control type name of the marked element.
    pub control_type: String,
    /// Element center X in desktop pixels.
    pub center_x: f32,
    /// Element center Y in desktop pixels.
    pub center_y: f32,
    /// Element bounds in desktop pixels.
    pub bounds: Rect,
}

/// Annotates a PNG capture with numbered mark boxes and returns cached marks.
pub fn annotate_window_png(
    png_bytes: &[u8],
    source_bounds: &SourceBounds,
    elements: &[UiElementInfo],
    window_id: u64,
) -> Result<(Vec<u8>, Vec<CachedMark>)> {
    let (img_w, img_h, mut rgb) = image_ops::decode_png_rgb(png_bytes)?;
    let sx = if source_bounds.width == 0 || img_w == 0 {
        1.0
    } else {
        img_w as f32 / source_bounds.width as f32
    };
    let sy = if source_bounds.height == 0 || img_h == 0 {
        1.0
    } else {
        img_h as f32 / source_bounds.height as f32
    };
    let mut marks = Vec::new();
    let mut kept: Vec<Rect> = Vec::new();
    let mut canvas = Canvas {
        w: img_w,
        h: img_h,
        rgb: &mut rgb,
    };
    for element in elements {
        if marks.len() >= MAX_MARKS {
            break;
        }
        let bounds = element.bounds;
        if !eligible(element, source_bounds) || kept.iter().any(|r| nearly_same(r, &bounds)) {
            continue;
        }
        kept.push(bounds);
        let mark_id = marks.len() as u32 + 1;
        let color = PALETTE[(mark_id as usize - 1) % PALETTE.len()];
        let px = map_bounds(&bounds, source_bounds, img_w, img_h, sx, sy);
        canvas.border(&px, color);
        canvas.number(mark_id, px.x, px.y, color);
        marks.push(CachedMark {
            mark_id,
            window_id,
            name: element.name.clone(),
            automation_id: element.automation_id.clone(),
            control_type: element.control_type.clone(),
            center_x: bounds.x as f32 + bounds.width as f32 / 2.0,
            center_y: bounds.y as f32 + bounds.height as f32 / 2.0,
            bounds,
        });
    }
    let encoded = image_ops::encode_png_rgb(img_w, img_h, canvas.rgb)?;
    Ok((encoded, marks))
}

fn eligible(element: &UiElementInfo, source: &SourceBounds) -> bool {
    let b = element.bounds;
    if matches!(
        element.control_type.as_str(),
        "Window" | "Document" | "TitleBar"
    ) {
        return false;
    }
    let interactive =
        element.patterns != 0 || !element.name.is_empty() || !element.automation_id.is_empty();
    let elem_area = u64::from(b.width) * u64::from(b.height);
    let win_area = u64::from(source.width) * u64::from(source.height);
    let giant_passive = element.patterns == 0
        && win_area > 0
        && elem_area.saturating_mul(5) >= win_area.saturating_mul(4);
    if !interactive || giant_passive || b.width < 6 || b.height < 6 {
        return false;
    }
    let (bx, by) = (i64::from(b.x), i64::from(b.y));
    let (sx, sy) = (i64::from(source.x), i64::from(source.y));
    bx < sx + i64::from(source.width)
        && bx + i64::from(b.width) > sx
        && by < sy + i64::from(source.height)
        && by + i64::from(b.height) > sy
}

fn nearly_same(a: &Rect, b: &Rect) -> bool {
    (i64::from(a.x) - i64::from(b.x)).abs() <= 4
        && (i64::from(a.y) - i64::from(b.y)).abs() <= 4
        && (i64::from(a.width) - i64::from(b.width)).abs() <= 4
        && (i64::from(a.height) - i64::from(b.height)).abs() <= 4
}
