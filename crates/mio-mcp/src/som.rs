//! Set-of-Mark annotator: draws numbered boxes and digit pills onto PNGs.

use anyhow::Result;
use mio_proto::{Rect, UiElementInfo};

use crate::coords::SourceBounds;
use crate::image_ops;

/// Maximum number of marks placed on one annotated capture.
pub const MAX_MARKS: usize = 48;

/// 5x7 bitmap glyphs for ASCII digits `0..=9`, 5 bits per row (MSB left).
/// Stored flat: 7 rows per digit, digits `0..=9` in order.
const DIGITS: [u8; 70] = [
    0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110, // 0
    0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, // 1
    0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111, // 2
    0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110, // 3
    0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010, // 4
    0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110, // 5
    0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110, // 6
    0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000, // 7
    0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110, // 8
    0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100, // 9
];

const PALETTE: [[u8; 3]; 6] = [
    [230, 25, 75],
    [60, 180, 75],
    [0, 130, 200],
    [145, 30, 180],
    [245, 130, 48],
    [0, 128, 128],
];

/// Cached Set-of-Mark metadata for one annotated window capture.
#[derive(Debug, Clone)]
pub struct CachedMark {
    pub mark_id: u32,
    pub window_id: u64,
    pub name: String,
    pub automation_id: String,
    pub control_type: String,
    pub center_x: f32,
    pub center_y: f32,
    pub bounds: Rect,
}

#[derive(Debug, Clone, Copy)]
struct PxRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct Canvas<'a> {
    w: u32,
    h: u32,
    rgb: &'a mut [u8],
}

impl Canvas<'_> {
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 3]) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                let offset = ((py as u32 * self.w + px as u32) * 3) as usize;
                self.rgb[offset..offset + 3].copy_from_slice(&color);
            }
        }
    }

    fn border(&mut self, rect: &PxRect, color: [u8; 3]) {
        for t in 0..2 {
            let (x, y) = (rect.x + t, rect.y + t);
            let (w, h) = (rect.w - 2 * t, rect.h - 2 * t);
            self.fill(x, y, w, 2, color);
            self.fill(x, y + h - 2, w, 2, color);
            self.fill(x, y, 2, h, color);
            self.fill(x + w - 2, y, 2, h, color);
        }
    }

    fn number(&mut self, mark_id: u32, px: i32, py: i32, color: [u8; 3]) {
        let digits = mark_id.to_string();
        let pill_w = 2 + 12 * digits.len() as i32;
        let x = px.min((self.w as i32 - pill_w).max(0)).max(0);
        let y = py.min((self.h as i32 - 18).max(0)).max(0);
        self.fill(x, y, pill_w, 18, color);
        for (index, ch) in digits.chars().enumerate() {
            let Some(digit) = ch.to_digit(10) else {
                continue;
            };
            let gx = x + 4 + index as i32 * 12;
            let start = digit as usize * 7;
            for (row, bits) in DIGITS[start..start + 7].iter().enumerate() {
                for col in 0..5u32 {
                    if (bits >> (4 - col)) & 1 != 0 {
                        let cell = [255, 255, 255];
                        self.fill(gx + col as i32 * 2, y + 2 + row as i32 * 2, 2, 2, cell);
                    }
                }
            }
        }
    }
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

fn map_bounds(
    bounds: &Rect,
    source: &SourceBounds,
    img_w: u32,
    img_h: u32,
    sx: f32,
    sy: f32,
) -> PxRect {
    let px = |value: i64, origin: i64, scale: f32, extent: u32| -> i32 {
        (((value - origin) as f32) * scale)
            .round()
            .clamp(0.0, extent as f32) as i32
    };
    let x0 = px(i64::from(bounds.x), i64::from(source.x), sx, img_w);
    let y0 = px(i64::from(bounds.y), i64::from(source.y), sy, img_h);
    let x1 = px(
        i64::from(bounds.x) + i64::from(bounds.width),
        i64::from(source.x),
        sx,
        img_w,
    );
    let y1 = px(
        i64::from(bounds.y) + i64::from(bounds.height),
        i64::from(source.y),
        sy,
        img_h,
    );
    PxRect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(1),
        h: (y1 - y0).max(1),
    }
}
