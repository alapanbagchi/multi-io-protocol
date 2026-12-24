//! Fading vector trail and target halo rendering for teleports.

use std::time::Instant;

use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, ID2D1StrokeStyle};

use super::gpu::{set_brush, GpuResources};
use super::paint::{brush_color, ellipse_at, point};
use crate::model::TeleportTrail;

/// Draws all active teleport trails as fading outer/inner lines and a target halo.
// SAFETY: caller must pass a live single-threaded `ID2D1DeviceContext` and the
// matching `GpuResources` that own `context`, `brush`, and `geometry`.
pub(super) unsafe fn draw_teleport_trails(
    context: &ID2D1DeviceContext,
    resources: &GpuResources,
    trails: &[TeleportTrail],
    now: Instant,
) {
    for trail in trails {
        let total_ms = trail
            .expires_at
            .saturating_duration_since(trail.created_at)
            .as_millis() as f32;
        let elapsed_ms = now.saturating_duration_since(trail.created_at).as_millis() as f32;
        let progress = if total_ms <= f32::EPSILON {
            1.0
        } else {
            (elapsed_ms / total_ms).clamp(0.0, 1.0)
        };
        let fade = (1.0 - progress).powi(2);
        let from = point(
            trail.from_x - resources.origin_x,
            trail.from_y - resources.origin_y,
        );
        let to = point(
            trail.to_x - resources.origin_x,
            trail.to_y - resources.origin_y,
        );
        // SAFETY: `context` and `resources` are live single-threaded Direct2D
        // objects on this thread; each `set_brush` result is used before the next
        // `set_brush` call and all geometry coordinates are local to the overlay.
        unsafe {
            let outer = set_brush(resources, brush_color(trail.color, 0.22 * fade));
            context.DrawLine(from, to, outer, 5.0 * fade + 1.0, None::<&ID2D1StrokeStyle>);
            let core = set_brush(resources, brush_color(trail.color, 0.72 * fade));
            context.DrawLine(from, to, core, 2.0 * fade + 0.5, None::<&ID2D1StrokeStyle>);
            let origin = set_brush(resources, brush_color(trail.color, 0.55 * fade));
            context.FillEllipse(&ellipse_at(from.x, from.y, 3.0 * fade), origin);
            let halo = set_brush(resources, brush_color(trail.color, 0.60 * fade));
            context.DrawEllipse(
                &ellipse_at(to.x, to.y, 6.0 + 14.0 * progress),
                halo,
                2.0,
                None::<&ID2D1StrokeStyle>,
            );
        }
    }
}
