//! Themed cursor label badge rendering.

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;

use super::gpu::{set_brush, GpuResources};
use super::paint::{brush_color, ellipse_at};
use super::theme_paint::DARK_CORE_RGBA;
use crate::error::OverlayError;
use crate::model::RgbaColor;
use crate::theme::{BadgeSpec, BadgeStyle};

/// Parameters for rendering a themed cursor label badge.
pub(super) struct BadgePaint<'a> {
    pub(super) text: &'a str,
    pub(super) color: RgbaColor,
    pub(super) badge: &'a BadgeSpec,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) alpha: f32,
}

/// Draws the themed rounded label badge beside a cursor.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and
// matching `GpuResources` whose brush and text format belong to that context.
pub(super) unsafe fn draw_badge(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    paint: &BadgePaint<'_>,
) -> Result<(), OverlayError> {
    let BadgePaint {
        text,
        color,
        badge,
        cx,
        cy,
        alpha,
    } = *paint;
    let opacity = (badge.opacity * alpha).clamp(0.0, 1.0);
    let dark = badge.style == BadgeStyle::DarkPillWithDot;
    let dot_space = if dark { 9.0 } else { 0.0 };
    let text_width = (text.chars().count() as f32 * 7.0).max(4.0);
    let width = (text_width + 12.0 + dot_space).max(22.0 + dot_space);
    let height = badge.height;
    let left = cx + badge.offset_x;
    let top = cy + badge.offset_y;
    let rect = D2D_RECT_F {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    let radius = badge.corner_radius.clamp(0.0, height / 2.0);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    let shadow_rect = D2D_RECT_F {
        top: top + 1.0,
        bottom: top + height + 1.0,
        ..rect
    };
    let shadow_round = D2D1_ROUNDED_RECT {
        rect: shadow_rect,
        radiusX: radius,
        radiusY: radius,
    };
    let shadow_color = D2D1_COLOR_F {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.28 * opacity,
    };
    // SAFETY: `context` and `resources` are live single-threaded Direct2D
    // objects; `shadow` is the reusable brush and is consumed before reuse.
    unsafe {
        let shadow = set_brush(resources, shadow_color);
        context.FillRoundedRectangle(&shadow_round, shadow);
    }
    let text_left = if dark {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; the dark pill brush is consumed before the next `set_brush`.
        unsafe {
            let fill = set_brush(resources, brush_color(RgbaColor(DARK_CORE_RGBA), opacity));
            context.FillRoundedRectangle(&rounded, fill);
        }
        if badge.border_width > 0.0 {
            // SAFETY: `context` and `resources` are live single-threaded Direct2D
            // objects; `round_stroke` belongs to the same factory and stays alive.
            unsafe {
                let border = set_brush(resources, brush_color(color, opacity));
                context.DrawRoundedRectangle(
                    &rounded,
                    border,
                    badge.border_width,
                    &resources.geometry.round_stroke,
                );
            }
        }
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; `dot` is stack-owned and the brush is used only for this fill.
        unsafe {
            let dot = ellipse_at(left + 8.0, top + height / 2.0, 3.0);
            let dot_brush = set_brush(resources, brush_color(color, opacity));
            context.FillEllipse(&dot, dot_brush);
        }
        left + 15.0
    } else {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; the fill brush is consumed immediately by the rounded fill.
        unsafe {
            let fill = set_brush(resources, brush_color(color, opacity));
            context.FillRoundedRectangle(&rounded, fill);
        }
        left + 6.0
    };
    if !text.is_empty() {
        let text_rect = D2D_RECT_F {
            left: text_left,
            top: top + 1.0,
            right: left + width - 4.0,
            bottom: top + height - 1.0,
        };
        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: opacity,
        };
        if let Some(format) = &resources.text_format {
            let wide: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: `wide` is a valid UTF-16 buffer alive until after `DrawText`
            // returns, `format` and the brush are live Direct2D/DirectWrite
            // objects, and `text_rect` is stack-owned for the call.
            unsafe {
                let text_brush = set_brush(resources, white);
                context.DrawText(
                    &wide,
                    format,
                    &text_rect,
                    text_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }
    Ok(())
}
