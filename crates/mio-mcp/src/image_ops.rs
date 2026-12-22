//! Pure-Rust PNG encoding/decoding and fast sampled pixel-diff helpers.

use std::io::Cursor;

use anyhow::{bail, Context, Result};

/// Decodes PNG bytes into an 8-bit RGB buffer `(width, height, rgb)`.
///
/// Supports RGB, RGBA, Grayscale, GrayscaleAlpha, and palette inputs by
/// letting the `png` crate expand palettes, tRNS alpha, and 16-bit samples.
pub fn decode_png_rgb(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().context("failed to read PNG header")?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .context("failed to decode PNG frame")?;
    let data = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => data.to_vec(),
        png::ColorType::Rgba => data
            .chunks_exact(4)
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .flat_map(|px| [px[0], px[0], px[0]])
            .collect(),
        other => bail!("unsupported PNG color type after expansion: {other:?}"),
    };
    let expected = info.width as usize * info.height as usize * 3;
    if rgb.len() != expected {
        bail!(
            "decoded RGB length {} does not match {}x{}",
            rgb.len(),
            info.width,
            info.height
        );
    }
    Ok((info.width, info.height, rgb))
}

/// Encodes an 8-bit RGB buffer as a PNG byte stream.
pub fn encode_png_rgb(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>> {
    let expected = width as usize * height as usize * 3;
    if width == 0 || height == 0 || rgb.len() != expected {
        bail!(
            "RGB buffer length {} does not match {}x{}",
            rgb.len(),
            width,
            height
        );
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .context("failed to write PNG header")?;
        writer
            .write_image_data(rgb)
            .context("failed to write PNG image data")?;
    }
    Ok(out)
}

/// Compares two RGB buffers by sampling every 4th pixel.
///
/// A pixel counts as changed when `|dr| + |dg| + |db| > 24`. Returns the
/// percentage of sampled pixels that changed (`0.0..=100.0`).
#[must_use]
pub fn pixel_diff_pct(a: &(u32, u32, Vec<u8>), b: &(u32, u32, Vec<u8>)) -> f32 {
    if a.0 != b.0 || a.1 != b.1 {
        return 100.0;
    }
    let total_pixels = a.0 as usize * a.1 as usize;
    if total_pixels == 0 {
        return 0.0;
    }
    let mut sampled = 0u32;
    let mut changed = 0u32;
    let mut index = 0usize;
    while index < total_pixels {
        let offset = index * 3;
        let (Some(pa), Some(pb)) = (a.2.get(offset..offset + 3), b.2.get(offset..offset + 3))
        else {
            break;
        };
        sampled += 1;
        let delta = u32::from(pa[0].abs_diff(pb[0]))
            + u32::from(pa[1].abs_diff(pb[1]))
            + u32::from(pa[2].abs_diff(pb[2]));
        if delta > 24 {
            changed += 1;
        }
        index += 4;
    }
    if sampled == 0 {
        0.0
    } else {
        changed as f32 / sampled as f32 * 100.0
    }
}
