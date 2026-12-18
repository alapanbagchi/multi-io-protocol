//! Themed Direct2D cursor arrow and badge rendering.

use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1DeviceContext, ID2D1PathGeometry, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;

use super::gpu::{set_brush, GpuResources};
use super::paint::{brush_color, ellipse_at};
use crate::error::OverlayError;
use crate::model::RgbaColor;
use crate::theme::{BadgeSpec, BadgeStyle, CursorTheme, FillStyle};

const DARK_CORE_RGBA: u32 = 0x1818_1BFF;

fn translation(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: x,
        M32: y,
    }
}

fn identity() -> Matrix3x2 {
    translation(0.0, 0.0)
}

/// Draws a themed arrow polygon using cached Direct2D path geometry.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_theme_arrow(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    theme: &CursorTheme,
    geometry: &ID2D1PathGeometry,
    seat_color: RgbaColor,
    cx: f32,
    cy: f32,
    policy_blocked: bool,
    alpha: f32,
) -> Result<(), OverlayError> {
    let fill_color = if policy_blocked {
        brush_color(RgbaColor(theme.blocked_rgba), alpha)
    } else {
        match theme.fill {
            FillStyle::Accent => brush_color(seat_color, alpha),
            FillStyle::DarkCore => brush_color(RgbaColor(DARK_CORE_RGBA), alpha),
            FillStyle::Custom(rgba) => brush_color(RgbaColor(rgba), alpha),
        }
    };
    let shadow_alpha = (theme.shadow.opacity * alpha).clamp(0.0, 1.0);
    unsafe {
        context.SetTransform(&translation(cx + theme.shadow.dx, cy + theme.shadow.dy));
        let shadow = set_brush(
            resources,
            D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: shadow_alpha,
            },
        );
        context.FillGeometry(geometry, shadow, None::<&ID2D1Brush>);
        context.SetTransform(&translation(cx, cy));
        let fill = set_brush(resources, fill_color);
        context.FillGeometry(geometry, fill, None::<&ID2D1Brush>);
    }
    let outline_color = if theme.outline_width <= 0.0 {
        None
    } else if theme.outline_use_accent {
        Some(brush_color(seat_color, alpha))
    } else if theme.outline_rgba == 0 {
        None
    } else {
        Some(brush_color(RgbaColor(theme.outline_rgba), alpha))
    };
    if let Some(color) = outline_color {
        unsafe {
            let outline = set_brush(resources, color);
            context.DrawGeometry(
                geometry,
                outline,
                theme.outline_width,
                &resources.geometry.round_stroke,
            );
        }
    }
    unsafe { context.SetTransform(&identity()) };
    Ok(())
}

/// Draws the themed rounded label badge beside a cursor.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_badge(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    text: &str,
    color: RgbaColor,
    badge: &BadgeSpec,
    cx: f32,
    cy: f32,
    alpha: f32,
) -> Result<(), OverlayError> {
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
    unsafe {
        let shadow = set_brush(resources, shadow_color);
        context.FillRoundedRectangle(&shadow_round, shadow);
    }
    let text_left = if dark {
        unsafe {
            let fill = set_brush(resources, brush_color(RgbaColor(DARK_CORE_RGBA), opacity));
            context.FillRoundedRectangle(&rounded, fill);
        }
        if badge.border_width > 0.0 {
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
        unsafe {
            let dot = ellipse_at(left + 8.0, top + height / 2.0, 3.0);
            let dot_brush = set_brush(resources, brush_color(color, opacity));
            context.FillEllipse(&dot, dot_brush);
        }
        left + 15.0
    } else {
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
