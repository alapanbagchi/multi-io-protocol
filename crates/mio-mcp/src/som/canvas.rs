//! Pixel drawing primitives for Set-of-Mark overlays.

use mio_proto::Rect;

use crate::coords::SourceBounds;

pub(super) const PALETTE: [[u8; 3]; 6] = [
    [230, 25, 75],
    [60, 180, 75],
    [0, 130, 200],
    [145, 30, 180],
    [245, 130, 48],
    [0, 128, 128],
];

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

pub(super) struct PxRect {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: i32,
    pub(super) h: i32,
}

pub(super) struct Canvas<'a> {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) rgb: &'a mut [u8],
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

    pub(super) fn border(&mut self, rect: &PxRect, color: [u8; 3]) {
        for t in 0..2 {
            let (x, y) = (rect.x + t, rect.y + t);
            let (w, h) = (rect.w - 2 * t, rect.h - 2 * t);
            self.fill(x, y, w, 2, color);
            self.fill(x, y + h - 2, w, 2, color);
            self.fill(x, y, 2, h, color);
            self.fill(x + w - 2, y, 2, h, color);
        }
    }

    pub(super) fn number(&mut self, mark_id: u32, px: i32, py: i32, color: [u8; 3]) {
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

pub(super) fn map_bounds(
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
