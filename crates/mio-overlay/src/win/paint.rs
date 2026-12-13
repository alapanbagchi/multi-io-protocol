//! Small Direct2D drawing primitives shared by the overlay sprites.

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;

use super::gpu::GpuResources;
use crate::error::OverlayError;
use crate::model::{Annotation, AnnotationKind, CursorStyle, RgbaColor};

pub(super) fn transparent() -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }
}

pub(super) fn brush_color(color: RgbaColor, alpha_scale: f32) -> D2D1_COLOR_F {
    let (r, g, b, a) = color.to_f32_rgba();
    D2D1_COLOR_F {
        r,
        g,
        b,
        a: (a * alpha_scale).clamp(0.0, 1.0),
    }
}

pub(super) fn point(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

pub(super) fn ellipse_at(x: f32, y: f32, radius: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: point(x, y),
        radiusX: radius,
        radiusY: radius,
    }
}

pub(super) unsafe fn solid_brush(
    context: &ID2D1DeviceContext,
    color: D2D1_COLOR_F,
) -> Result<ID2D1SolidColorBrush, OverlayError> {
    Ok(unsafe { context.CreateSolidColorBrush(&color, None) }?)
}

/// Draws the seat cursor glyph and pressed-button ring for one cursor style.
pub(super) unsafe fn draw_cursor_shape(
    context: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    style: CursorStyle,
    cx: f32,
    cy: f32,
    pressed_buttons: u32,
) {
    unsafe {
        match style {
            CursorStyle::Arrow => {}
            CursorStyle::Crosshair => {
                let line = |x0, y0, x1, y1| {
                    context.DrawLine(
                        point(x0, y0),
                        point(x1, y1),
                        brush,
                        2.5,
                        None::<&ID2D1StrokeStyle>,
                    );
                };
                line(cx - 12.0, cy, cx + 12.0, cy);
                line(cx, cy - 12.0, cx, cy + 12.0);
                context.FillEllipse(&ellipse_at(cx, cy, 3.5), brush);
            }
            CursorStyle::PointerDot => {
                context.FillEllipse(&ellipse_at(cx, cy, 7.0), brush);
            }
            CursorStyle::Ring => {
                context.DrawEllipse(
                    &ellipse_at(cx, cy, 11.0),
                    brush,
                    2.5,
                    None::<&ID2D1StrokeStyle>,
                );
                context.FillEllipse(&ellipse_at(cx, cy, 3.0), brush);
            }
        }
    }
    let _ = pressed_buttons;
}

/// Draws the pressed-button feedback ring around a cursor hotspot.
pub(super) unsafe fn draw_pressed_ring(
    context: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
) {
    unsafe {
        context.DrawEllipse(
            &ellipse_at(cx, cy, radius),
            brush,
            1.5,
            None::<&ID2D1StrokeStyle>,
        );
    }
}

/// Draws a rectangle or click-pulse annotation shape at overlay-local coordinates.
pub(super) unsafe fn draw_annotation_shape(
    context: &ID2D1DeviceContext,
    annotation: &Annotation,
    x: f32,
    y: f32,
) -> Result<(), OverlayError> {
    match annotation.kind {
        AnnotationKind::HighlightRect => {
            let rect = D2D_RECT_F {
                left: x,
                top: y,
                right: x + annotation.w.max(1.0),
                bottom: y + annotation.h.max(1.0),
            };
            let fill = unsafe { solid_brush(context, brush_color(annotation.color, 0.22))? };
            let outline = unsafe { solid_brush(context, brush_color(annotation.color, 0.95))? };
            unsafe {
                context.FillRectangle(&rect, &fill);
                context.DrawRectangle(&rect, &outline, 2.0, None::<&ID2D1StrokeStyle>);
            }
        }
        AnnotationKind::PulseClick => {
            let radius = (annotation.w.max(annotation.h).max(24.0) / 2.0).min(80.0);
            let pulse = ellipse_at(x, y, radius);
            let fill = unsafe { solid_brush(context, brush_color(annotation.color, 0.25))? };
            let outline = unsafe { solid_brush(context, brush_color(annotation.color, 0.90))? };
            unsafe {
                context.FillEllipse(&pulse, &fill);
                context.DrawEllipse(&pulse, &outline, 2.0, None::<&ID2D1StrokeStyle>);
            }
        }
        AnnotationKind::Label => {}
    }
    Ok(())
}

/// Draws a rounded, colored text box used by seat badges and label annotations.
pub(super) unsafe fn draw_boxed_text(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    text: &str,
    rect: D2D_RECT_F,
    color: RgbaColor,
    alpha: f32,
) -> Result<(), OverlayError> {
    let background = unsafe { solid_brush(context, brush_color(color, alpha))? };
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 4.0,
        radiusY: 4.0,
    };
    unsafe { context.FillRoundedRectangle(&rounded, &background) };
    if text.is_empty() {
        return Ok(());
    }
    let Some(format) = &resources.text_format else {
        return Ok(());
    };
    let white = D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let text_brush = unsafe { solid_brush(context, white)? };
    let text_rect = D2D_RECT_F {
        left: rect.left + 6.0,
        top: rect.top + 1.0,
        right: rect.right - 4.0,
        bottom: rect.bottom,
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        context.DrawText(
            &wide,
            format,
            &text_rect,
            &text_brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
    Ok(())
}
