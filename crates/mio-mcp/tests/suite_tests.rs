//! Pure unit tests for image ops and Set-of-Mark annotation.

use mio_mcp::coords::SourceBounds;
use mio_mcp::image_ops::{decode_png_rgb, encode_png_rgb, pixel_diff_pct};
use mio_mcp::som::annotate_window_png;
use mio_proto::{Rect, UiElementInfo, UI_PATTERN_INVOKE};

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn element(automation_id: &str, name: &str, bounds: Rect, patterns: u32) -> UiElementInfo {
    UiElementInfo {
        automation_id: automation_id.to_owned(),
        name: name.to_owned(),
        control_type: "Button".to_owned(),
        bounds,
        patterns,
        depth: 1,
    }
}

fn solid_rgb(width: u32, height: u32, color: [u8; 3]) -> (u32, u32, Vec<u8>) {
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for _ in 0..width * height {
        rgb.extend_from_slice(&color);
    }
    (width, height, rgb)
}

#[test]
fn image_ops_roundtrip_and_pixel_diff() {
    let (width, height, mut rgb) = solid_rgb(8, 8, [10, 20, 30]);
    for (index, byte) in rgb.iter_mut().enumerate() {
        *byte = (index % 251) as u8;
    }
    let png = encode_png_rgb(width, height, &rgb).expect("encode");
    let (dw, dh, decoded) = decode_png_rgb(&png).expect("decode");
    assert_eq!((dw, dh), (width, height));
    assert_eq!(decoded, rgb);

    let base = (width, height, decoded.clone());
    assert_eq!(pixel_diff_pct(&base, &base), 0.0);

    let different = solid_rgb(width, height, [250, 250, 250]);
    let diff = pixel_diff_pct(&base, &different);
    assert!(diff > 99.0 && diff <= 100.0, "diff was {diff}");

    let mismatched = solid_rgb(4, 4, [0, 0, 0]);
    assert_eq!(pixel_diff_pct(&base, &mismatched), 100.0);
}

#[test]
fn image_ops_decodes_rgba_and_grayscale_pngs() {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("rgba header");
        writer
            .write_image_data(&[255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 9, 8, 7, 6])
            .expect("rgba data");
    }
    let (w, h, rgb) = decode_png_rgb(&out).expect("decode rgba");
    assert_eq!((w, h), (2, 2));
    assert_eq!(rgb, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 8, 7]);

    let mut gray = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut gray, 2, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("gray header");
        writer.write_image_data(&[40, 200]).expect("gray data");
    }
    let (_, _, gray_rgb) = decode_png_rgb(&gray).expect("decode gray");
    assert_eq!(gray_rgb, vec![40, 40, 40, 200, 200, 200]);
}

#[test]
fn som_annotate_filters_dedupes_and_draws_marks() {
    let (width, height, white) = solid_rgb(120, 80, [255, 255, 255]);
    let base_png = encode_png_rgb(width, height, &white).expect("base png");
    let source = SourceBounds {
        x: 0,
        y: 0,
        width,
        height,
    };
    let elements = vec![
        element("ok", "OK", rect(10, 10, 30, 20), UI_PATTERN_INVOKE),
        // Duplicate within 4px is skipped.
        element("ok_dup", "OK dup", rect(11, 10, 30, 20), UI_PATTERN_INVOKE),
        // Too small is skipped.
        element("tiny", "Tiny", rect(5, 5, 4, 4), UI_PATTERN_INVOKE),
        // Non-interactive is skipped.
        element("", "", rect(20, 40, 20, 12), 0),
        // Outside source bounds is skipped.
        element("off", "Off", rect(200, 10, 20, 12), UI_PATTERN_INVOKE),
        // Non-empty name is enough even without patterns.
        element("", "Cancel", rect(60, 30, 30, 20), 0),
    ];
    let (annotated_png, marks) =
        annotate_window_png(&base_png, &source, &elements, 42).expect("annotate");
    assert_eq!(marks.len(), 2);
    assert_eq!(marks[0].mark_id, 1);
    assert_eq!(marks[0].window_id, 42);
    assert_eq!(marks[0].name, "OK");
    assert_eq!(marks[0].automation_id, "ok");
    assert!((marks[0].center_x - 25.0).abs() < f32::EPSILON);
    assert!((marks[0].center_y - 20.0).abs() < f32::EPSILON);
    assert_eq!(marks[1].mark_id, 2);
    assert_eq!(marks[1].name, "Cancel");
    assert!((marks[1].center_x - 75.0).abs() < f32::EPSILON);

    let (aw, ah, rgb) = decode_png_rgb(&annotated_png).expect("decode annotated");
    assert_eq!((aw, ah), (width, height));
    let pixel = |x: u32, y: u32| -> [u8; 3] {
        let off = ((y * aw + x) * 3) as usize;
        [rgb[off], rgb[off + 1], rgb[off + 2]]
    };
    // Border pixel of first mark is palette-colored, not white.
    assert_ne!(pixel(10, 10), [255, 255, 255]);
    // Label pill has palette background and white bitmap digit pixels.
    let mut background = 0u32;
    let mut digit_pixels = 0u32;
    for y in 10..28 {
        for x in 10..24 {
            if pixel(x, y) == [255, 255, 255] {
                digit_pixels += 1;
            } else {
                background += 1;
            }
        }
    }
    assert!(background > 20, "pill background pixels: {background}");
    assert!(digit_pixels > 0, "white digit pixels: {digit_pixels}");
    // An untouched pixel outside any mark remains white.
    assert_eq!(pixel(110, 70), [255, 255, 255]);
}
