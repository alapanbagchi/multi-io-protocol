//! Annotation rectangle, click-pulse, and label rendering helpers.

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

use super::gpu::GpuResources;
use super::paint::{draw_annotation_shape, draw_boxed_text};
use crate::error::OverlayError;
use crate::model::{Annotation, AnnotationKind};

/// Draws one highlight, click-pulse, or label annotation in overlay-local space.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and the
// matching `GpuResources` whose brush and stroke style belong to that context.
pub(super) unsafe fn draw_annotation(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    annotation: &Annotation,
) -> Result<(), OverlayError> {
    let x = annotation.x - resources.origin_x;
    let y = annotation.y - resources.origin_y;
    match annotation.kind {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects on this thread; coordinates are converted to overlay-local space.
        AnnotationKind::HighlightRect | AnnotationKind::PulseClick => unsafe {
            draw_annotation_shape(context, resources, annotation, x, y)?;
        },
        AnnotationKind::Label => {
            let width = if annotation.w > 0.0 {
                annotation.w
            } else {
                (annotation.text.chars().count() as f32 * 7.0 + 14.0).max(24.0)
            };
            let height = if annotation.h > 0.0 {
                annotation.h
            } else {
                20.0
            };
            let rect = D2D_RECT_F {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            // SAFETY: `context` and `resources` are live single-threaded Direct2D
            // objects, `rect` is stack-owned, and `annotation.text` outlives the call.
            unsafe {
                draw_boxed_text(
                    context,
                    resources,
                    &annotation.text,
                    rect,
                    annotation.color,
                    0.88,
                )?;
            }
        }
    }
    Ok(())
}
