//! BGRA to PNG encoding with proportional downscaling and wire-size fallback.

use mio_core::BackendError;
use mio_proto::{CaptureFrame, MAX_CAPTURE_BYTES};

const DEFAULT_MAX_WIDTH: u32 = 1280;

pub(super) fn encode_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    max_width: u32,
) -> Result<CaptureFrame, BackendError> {
    if width == 0 || height == 0 {
        return Err(BackendError::Fault(
            "cannot encode empty capture".to_owned(),
        ));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| BackendError::Fault("capture dimensions overflow".to_owned()))?;
    if bgra.len() < expected {
        return Err(BackendError::Fault("capture buffer too small".to_owned()));
    }

    let cap = if max_width == 0 {
        DEFAULT_MAX_WIDTH
    } else {
        max_width
    };
    let mut out_w = width.min(cap).max(1);
    loop {
        let out_h = scaled_height(width, height, out_w);
        let rgb = bgra_to_rgb(bgra, width, height, out_w, out_h);
        let data = encode_png(out_w, out_h, &rgb)?;
        if data.len() <= MAX_CAPTURE_BYTES {
            return Ok(CaptureFrame {
                width: out_w,
                height: out_h,
                mime_type: "image/png".to_owned(),
                data,
            });
        }
        if out_w <= 8 {
            return Err(BackendError::Fault(
                "encoded capture exceeds MAX_CAPTURE_BYTES".to_owned(),
            ));
        }
        // Retry at half width once (and keep halving only if still over limit).
        out_w = (out_w / 2).max(1);
    }
}

fn scaled_height(width: u32, height: u32, out_w: u32) -> u32 {
    if out_w >= width {
        return height;
    }
    let scaled = u64::from(height) * u64::from(out_w) / u64::from(width);
    u32::try_from(scaled.max(1)).unwrap_or(u32::MAX)
}

fn bgra_to_rgb(bgra: &[u8], src_w: u32, src_h: u32, out_w: u32, out_h: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((out_w as usize) * (out_h as usize) * 3);
    if out_w == src_w && out_h == src_h {
        for pixel in bgra
            .chunks_exact(4)
            .take((src_w as usize) * (src_h as usize))
        {
            rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
        return rgb;
    }
    for oy in 0..out_h {
        let sy = (u64::from(oy) * u64::from(src_h) / u64::from(out_h)).min(u64::from(src_h - 1))
            as usize;
        for ox in 0..out_w {
            let sx = (u64::from(ox) * u64::from(src_w) / u64::from(out_w)).min(u64::from(src_w - 1))
                as usize;
            let idx = (sy * src_w as usize + sx) * 4;
            rgb.extend_from_slice(&[bgra[idx + 2], bgra[idx + 1], bgra[idx]]);
        }
    }
    rgb
}

fn encode_png(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, BackendError> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder
        .write_header()
        .map_err(|err| BackendError::Fault(format!("PNG header failed: {err}")))?;
    writer
        .write_image_data(rgb)
        .map_err(|err| BackendError::Fault(format!("PNG encode failed: {err}")))?;
    writer
        .finish()
        .map_err(|err| BackendError::Fault(format!("PNG finish failed: {err}")))?;
    Ok(data)
}
