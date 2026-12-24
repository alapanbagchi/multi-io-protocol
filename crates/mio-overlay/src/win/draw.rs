//! Direct2D rendering pass, cursor/badge/annotation sprites, and no-op fallback.

use std::mem::ManuallyDrop;
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1Image, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGISurface, DXGI_PRESENT};

use super::annotation_paint::draw_annotation;
use super::badge_paint::{draw_badge, BadgePaint};
use super::gpu::{self, set_brush, GpuResources};
use super::paint::{brush_color, draw_cursor_shape, draw_pressed_ring, transparent};
use super::theme_paint::{draw_theme_arrow, ArrowPaint};
use super::trail_paint::draw_teleport_trails;
use crate::error::OverlayError;
use crate::model::{CursorStyle, OverlaySnapshot, RgbaColor, SeatCursorState};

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
        // SAFETY: `gpu` was created on this render thread and owns live D3D11,
        // DXGI, Direct2D, and DirectComposition resources bound to the open window.
        if let Err(error) = unsafe { render_snapshot(gpu, snapshot) } {
            tracing::warn!(%error, "overlay GPU frame failed; disabling hardware rendering");
            self.gpu = None;
        }
    }
}

/// Renders one snapshot to the swap-chain back buffer and commits it.
// SAFETY: caller must pass `GpuResources` created on the current UI thread whose
// DirectComposition visual is bound to a live overlay window on that same thread.
unsafe fn render_snapshot(
    resources: &GpuResources,
    snapshot: &OverlaySnapshot,
) -> Result<(), OverlayError> {
    // SAFETY: the swap chain was created with two buffers (`BufferCount: 2`) and
    // remains live inside `resources`, so index 0 is a valid back-buffer index.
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
    // SAFETY: `surface` is the live BGRA swap-chain buffer just acquired and
    // `props` matches its pixel format; the single-threaded context stays on this thread.
    let target = unsafe {
        resources
            .d2d_context
            .CreateBitmapFromDxgiSurface(&surface, Some(&props))
    }?;
    let context = &resources.d2d_context;
    // SAFETY: `context`, `resources`, and `target` are live single-threaded
    // Direct2D/DXGI/DirectComposition objects used only on this render thread;
    // target is set, cleared after `EndDraw`, and presented/committed safely.
    unsafe {
        context.SetTarget(&target);
        context.BeginDraw();
        context.Clear(Some(&transparent()));
        if snapshot.global_visible {
            for annotation in &snapshot.annotations {
                draw_annotation(context, resources, annotation)?;
            }
            draw_teleport_trails(context, resources, &snapshot.trails, Instant::now());
            for cursor in &snapshot.cursors {
                draw_cursor(context, resources, snapshot, cursor)?;
            }
        }
        let end_result = context.EndDraw(None, None);
        context.SetTarget(None::<&ID2D1Image>);
        end_result?;
        resources.swapchain.Present(1, DXGI_PRESENT(0)).ok()?;
        resources.dcomp_device.Commit()?;
    }
    Ok(())
}

// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and
// matching `GpuResources`; the snapshot and cursor borrows are valid for the iteration.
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
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects on this thread; `geometry` came from `resources.geometry`'s cache.
        unsafe {
            draw_theme_arrow(
                context,
                resources,
                &ArrowPaint {
                    theme,
                    geometry: &geometry,
                    seat_color: cursor.config.color,
                    cx,
                    cy,
                    policy_blocked: cursor.policy_blocked,
                    alpha,
                },
            )?;
        }
    } else {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; `ring_brush` is borrowed from `resources` only for this draw.
        unsafe {
            let ring_brush = set_brush(resources, ring_color);
            draw_cursor_shape(context, ring_brush, cursor.config.cursor_style, cx, cy);
        }
    }
    if cursor.pressed_buttons != 0 {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; `ring_brush` is borrowed from `resources` only for this draw.
        unsafe {
            let ring_brush = set_brush(resources, ring_color);
            draw_pressed_ring(context, ring_brush, cx, cy, theme.pressed_ring_radius);
        }
    }
    if !cursor.config.badge_text.is_empty() {
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects; the badge text and theme references remain alive for the call.
        unsafe {
            draw_badge(
                context,
                resources,
                &BadgePaint {
                    text: &cursor.config.badge_text,
                    color: cursor.config.color,
                    badge: &theme.badge,
                    cx,
                    cy,
                    alpha,
                },
            )?;
        }
    }
    Ok(())
}
