//! Themed Direct2D cursor arrow rendering.

use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1Brush, ID2D1DeviceContext, ID2D1PathGeometry};

use super::gpu::{set_brush, GpuResources};
use super::paint::brush_color;
use crate::error::OverlayError;
use crate::model::RgbaColor;
use crate::theme::{CursorTheme, FillStyle};

pub(super) const DARK_CORE_RGBA: u32 = 0x1818_1BFF;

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

/// Parameters for rendering a themed arrow cursor.
pub(super) struct ArrowPaint<'a> {
    pub(super) theme: &'a CursorTheme,
    pub(super) geometry: &'a ID2D1PathGeometry,
    pub(super) seat_color: RgbaColor,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) policy_blocked: bool,
    pub(super) alpha: f32,
}

/// Draws a themed arrow polygon using cached Direct2D path geometry.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and
// matching `GpuResources` whose geometry cache owns the supplied path geometry.
pub(super) unsafe fn draw_theme_arrow(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    paint: &ArrowPaint<'_>,
) -> Result<(), OverlayError> {
    let ArrowPaint {
        theme,
        geometry,
        seat_color,
        cx,
        cy,
        policy_blocked,
        alpha,
    } = *paint;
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
    // SAFETY: `context` and `resources` are live single-threaded Direct2D objects
    // on this thread; `geometry` is a live path geometry from the same factory and
    // each brush is consumed before the next `set_brush` call.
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
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; `geometry` and `round_stroke` are live resources owned by
        // `resources`, and `outline` is consumed by this draw call.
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
    // SAFETY: `context` is the same live single-threaded Direct2D context; the
    // identity transform is stack-owned and copied into the context.
    unsafe { context.SetTransform(&identity()) };
    Ok(())
}
