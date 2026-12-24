//! Small Direct2D drawing primitives shared by the overlay sprites.

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;

use super::gpu::{set_brush, GpuResources};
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

/// Draws the seat cursor glyph for one non-arrow cursor style.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and a
// solid brush created by that context's Direct2D device resources.
pub(super) unsafe fn draw_cursor_shape(
    context: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    style: CursorStyle,
    cx: f32,
    cy: f32,
) {
    // SAFETY: `context` and `brush` are live single-threaded Direct2D objects
    // on this thread; all points/radii are finite local coordinates and every
    // draw call borrows `brush` only for the duration of the call.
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
}

/// Draws the pressed-button feedback ring around a cursor hotspot.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and a
// solid brush belonging to the same Direct2D device context.
pub(super) unsafe fn draw_pressed_ring(
    context: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
) {
    // SAFETY: `context` and `brush` are live single-threaded Direct2D objects
    // on this thread; the ellipse is stack-owned and copied by `DrawEllipse`.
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
// SAFETY: caller must pass a live `ID2D1DeviceContext` and matching
// `GpuResources` whose brush is owned by that context's graphics device.
pub(super) unsafe fn draw_annotation_shape(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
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
            // SAFETY: `resources` owns a live brush from the same single-threaded
            // context; each `set_brush` result is consumed before the next call.
            unsafe {
                let fill = set_brush(resources, brush_color(annotation.color, 0.22));
                context.FillRectangle(&rect, fill);
                let outline = set_brush(resources, brush_color(annotation.color, 0.95));
                context.DrawRectangle(&rect, outline, 2.0, None::<&ID2D1StrokeStyle>);
            }
        }
        AnnotationKind::PulseClick => {
            let radius = (annotation.w.max(annotation.h).max(24.0) / 2.0).min(80.0);
            let pulse = ellipse_at(x, y, radius);
            // SAFETY: `resources` owns a live brush from the same single-threaded
            // context; each `set_brush` result is consumed before the next call.
            unsafe {
                let fill = set_brush(resources, brush_color(annotation.color, 0.25));
                context.FillEllipse(&pulse, fill);
                let outline = set_brush(resources, brush_color(annotation.color, 0.90));
                context.DrawEllipse(&pulse, outline, 2.0, None::<&ID2D1StrokeStyle>);
            }
        }
        AnnotationKind::Label => {}
    }
    Ok(())
}

/// Draws a rounded, colored text box used by seat badges and label annotations.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and
// matching `GpuResources`, plus UTF-16 text data that remains alive for each call.
pub(super) unsafe fn draw_boxed_text(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    text: &str,
    rect: D2D_RECT_F,
    color: RgbaColor,
    alpha: f32,
) -> Result<(), OverlayError> {
    // SAFETY: `resources.brush` is live and belongs to the same single-threaded
    // context; the returned reference is used before any later `set_brush`.
    let background = unsafe { set_brush(resources, brush_color(color, alpha)) };
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: 4.0,
        radiusY: 4.0,
    };
    // SAFETY: `context` and `background` are live Direct2D objects on this
    // thread, and `rounded` is stack-owned for the duration of the call.
    unsafe { context.FillRoundedRectangle(&rounded, background) };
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
    // SAFETY: `resources.brush` is live and owned by this single-threaded
    // context; `text_brush` is consumed by `DrawText` before the next call.
    let text_brush = unsafe { set_brush(resources, white) };
    let text_rect = D2D_RECT_F {
        left: rect.left + 6.0,
        top: rect.top + 1.0,
        right: rect.right - 4.0,
        bottom: rect.bottom,
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `wide` is a valid UTF-16 buffer alive until after `DrawText`
    // returns, format/text_brush are live Direct2D objects, and `text_rect` is
    // stack-owned; the slice is passed without an explicit length.
    unsafe {
        context.DrawText(
            &wide,
            format,
            &text_rect,
            text_brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
    Ok(())
}
