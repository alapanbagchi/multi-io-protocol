//! Direct2D rendering pass, cursor/badge/annotation sprites, and no-op fallback.

use std::mem::ManuallyDrop;
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1Image, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGISurface, DXGI_PRESENT};

use super::gpu::{self, set_brush, GpuResources};
use super::paint::{
    brush_color, draw_annotation_shape, draw_boxed_text, draw_cursor_shape, draw_pressed_ring,
    transparent,
};
use super::theme_paint::{draw_badge, draw_theme_arrow};
use super::trail_paint::draw_teleport_trails;
use crate::error::OverlayError;
use crate::model::{
    Annotation, AnnotationKind, CursorStyle, OverlaySnapshot, RgbaColor, SeatCursorState,
};

/// Overlay renderer that disables itself cleanly when GPU composition is unavailable.
#[derive(Debug)]
pub(super) struct OverlayDraw {
    gpu: Option<GpuResources>,
}

impl OverlayDraw {
    pub(super) fn new(hwnd: HWND, width: u32, height: u32, origin_x: f32, origin_y: f32) -> Self {
        Self {
            gpu: gpu::try_create_resources(hwnd, width, height, origin_x, origin_y),
        }
    }

    pub(super) fn resize(
        &mut self,
        hwnd: HWND,
        width: u32,
        height: u32,
        origin_x: f32,
        origin_y: f32,
    ) {
        self.gpu = gpu::try_create_resources(hwnd, width, height, origin_x, origin_y);
    }

    pub(super) fn render(&mut self, snapshot: &OverlaySnapshot) {
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        if let Err(error) = unsafe { render_snapshot(gpu, snapshot) } {
            tracing::warn!(%error, "overlay GPU frame failed; disabling hardware rendering");
            self.gpu = None;
        }
    }
}

/// Renders one snapshot to the swap-chain back buffer and commits it.
unsafe fn render_snapshot(
    resources: &GpuResources,
    snapshot: &OverlaySnapshot,
) -> Result<(), OverlayError> {
    let surface: IDXGISurface = unsafe { resources.swapchain.GetBuffer(0) }?;
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: ManuallyDrop::new(None),
    };
    let target = unsafe {
        resources
            .d2d_context
            .CreateBitmapFromDxgiSurface(&surface, Some(&props))
    }?;
    let context = &resources.d2d_context;
    unsafe {
        context.SetTarget(&target);
        context.BeginDraw();
        context.Clear(Some(&transparent()));
        for annotation in &snapshot.annotations {
            draw_annotation(context, resources, annotation)?;
        }
        draw_teleport_trails(context, resources, &snapshot.trails, Instant::now());
        for cursor in &snapshot.cursors {
            draw_cursor(context, resources, snapshot, cursor)?;
        }
        let end_result = context.EndDraw(None, None);
        context.SetTarget(None::<&ID2D1Image>);
        end_result?;
        resources.swapchain.Present(1, DXGI_PRESENT(0)).ok()?;
        resources.dcomp_device.Commit()?;
    }
    Ok(())
}

unsafe fn draw_cursor(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    snapshot: &OverlaySnapshot,
    cursor: &SeatCursorState,
) -> Result<(), OverlayError> {
    if !cursor.config.visible {
        return Ok(());
    }
    let theme = cursor
        .config
        .theme
        .as_ref()
        .unwrap_or(&snapshot.default_theme);
    let cx = cursor.x - resources.origin_x;
    let cy = cursor.y - resources.origin_y;
    let alpha = if cursor.yielded {
        theme.yielded_alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let ring_rgba = if cursor.policy_blocked {
        theme.blocked_rgba
    } else {
        cursor.config.color.0
    };
    let ring_color = brush_color(RgbaColor(ring_rgba), alpha);
    if cursor.config.cursor_style == CursorStyle::Arrow {
        let geometry = match resources.geometry.get_or_build(theme) {
            Ok(geometry) => geometry,
            Err(_) => resources.geometry.get_or_build(&snapshot.default_theme)?,
        };
        unsafe {
            draw_theme_arrow(
                context,
                resources,
                theme,
                &geometry,
                cursor.config.color,
                cx,
                cy,
                cursor.policy_blocked,
                alpha,
            )?;
        }
    } else {
        unsafe {
            let ring_brush = set_brush(resources, ring_color);
            draw_cursor_shape(
                context,
                ring_brush,
                cursor.config.cursor_style,
                cx,
                cy,
                cursor.pressed_buttons,
            );
        }
    }
    if cursor.pressed_buttons != 0 {
        unsafe {
            let ring_brush = set_brush(resources, ring_color);
            draw_pressed_ring(context, ring_brush, cx, cy, theme.pressed_ring_radius);
        }
    }
    if !cursor.config.badge_text.is_empty() {
        unsafe {
            draw_badge(
                context,
                resources,
                &cursor.config.badge_text,
                cursor.config.color,
                &theme.badge,
                cx,
                cy,
                alpha,
            )?;
        }
    }
    Ok(())
}

unsafe fn draw_annotation(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    annotation: &Annotation,
) -> Result<(), OverlayError> {
    let x = annotation.x - resources.origin_x;
    let y = annotation.y - resources.origin_y;
    match annotation.kind {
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
