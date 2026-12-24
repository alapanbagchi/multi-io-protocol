//! Adapter from `mio_core::OverlaySink` to the `mio_overlay` state store.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mio_core::{OverlayAnnotation, OverlaySink};
use mio_overlay::{
    Annotation, AnnotationKind as OverlayAnnotationKind, CursorStyle, CursorTheme, OverlayRenderer,
    OverlayStateStore, RgbaColor, SeatCursorState, SeatVisualConfig,
};
use mio_proto::{AnnotationKind as WireAnnotationKind, OverlayConfig, Region};
use parking_lot::RwLock;

/// Overlay sink that updates a shared state store and requests redraws.
pub struct OverlayStoreSink {
    state: Arc<OverlayStateStore>,
    renderer: Arc<dyn OverlayRenderer>,
    regions: Arc<RwLock<Vec<Region>>>,
}

impl fmt::Debug for OverlayStoreSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverlayStoreSink")
            .field("state", &self.state)
            .field("renderer", &"<dyn OverlayRenderer>")
            .finish()
    }
}

impl OverlayStoreSink {
    /// Creates a sink publishing snapshots into `state` and signaling `renderer`.
    #[must_use]
    pub fn new(
        state: Arc<OverlayStateStore>,
        renderer: Arc<dyn OverlayRenderer>,
        regions: Arc<RwLock<Vec<Region>>>,
    ) -> Self {
        Self {
            state,
            renderer,
            regions,
        }
    }

    /// Requests a redraw of the latest overlay snapshot.
    fn request_redraw(&self) {
        self.renderer.request_redraw();
    }

    /// Looks up the current cursor state for a seat, if present.
    fn cursor_for(&self, seat_id: u32) -> Option<SeatCursorState> {
        self.state
            .snapshot()
            .cursors
            .iter()
            .find(|cursor| cursor.seat_id == seat_id)
            .cloned()
    }

    /// Converts region-local logical coordinates into virtual-desktop pixels.
    fn physical(&self, region_id: u32, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let regions = self.regions.read();
        to_physical_regions(regions.as_slice(), region_id, x, y, w, h)
    }
}

impl OverlaySink for OverlayStoreSink {
    fn upsert_seat(&self, seat_id: u32, config: &OverlayConfig) {
        let visual = seat_visual_config(config);
        let next = match self.cursor_for(seat_id) {
            Some(mut cursor) => {
                cursor.config = visual;
                cursor
            }
            None => SeatCursorState {
                seat_id,
                x: 0.0,
                y: 0.0,
                pressed_buttons: 0,
                yielded: false,
                policy_blocked: false,
                config: visual,
            },
        };
        self.state.upsert_seat(next);
        self.request_redraw();
    }

    fn update_cursor(&self, seat_id: u32, region_id: u32, x: f32, y: f32, buttons: u32) {
        let (px, py, _, _) = self.physical(region_id, x, y, 0.0, 0.0);
        if !self.state.update_cursor_state(seat_id, px, py, buttons) {
            self.state.upsert_seat(SeatCursorState {
                seat_id,
                x: px,
                y: py,
                pressed_buttons: buttons,
                yielded: false,
                policy_blocked: false,
                config: SeatVisualConfig::default(),
            });
        }
        self.request_redraw();
    }

    fn update_status(&self, seat_id: u32, yielded: bool, policy_blocked: bool) {
        self.state
            .update_seat_flags(seat_id, yielded, policy_blocked);
        self.request_redraw();
    }

    fn annotate(&self, annotation: OverlayAnnotation<'_>) {
        let overlay_kind = match annotation.kind {
            WireAnnotationKind::Clear => {
                self.state.clear_seat_annotations(annotation.seat_id);
                self.request_redraw();
                return;
            }
            WireAnnotationKind::HighlightRect => OverlayAnnotationKind::HighlightRect,
            WireAnnotationKind::PulseClick => OverlayAnnotationKind::PulseClick,
            WireAnnotationKind::Label => OverlayAnnotationKind::Label,
        };
        let (px, py, pw, ph) = self.physical(
            annotation.region_id,
            annotation.x,
            annotation.y,
            annotation.w,
            annotation.h,
        );
        let color = self
            .cursor_for(annotation.seat_id)
            .map_or_else(|| SeatVisualConfig::default().color, |c| c.config.color);
        let entry = Annotation {
            seat_id: annotation.seat_id,
            kind: overlay_kind,
            x: px,
            y: py,
            w: pw,
            h: ph,
            color,
            text: annotation.text.to_owned(),
            expires_at: Instant::now() + Duration::from_millis(u64::from(annotation.ttl_ms)),
        };
        self.state.add_annotation(entry);
        self.request_redraw();
    }

    fn remove_seat(&self, seat_id: u32) {
        self.state.remove_seat(seat_id);
        self.request_redraw();
    }

    fn clear_all(&self) {
        self.state.clear_all();
        self.request_redraw();
    }
}

#[cfg(windows)]
fn to_physical_regions(
    regions: &[Region],
    region_id: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> (f32, f32, f32, f32) {
    let Some((px, py)) = mio_backend_win::region_to_physical(regions, region_id, x, y) else {
        return (x, y, w, h);
    };
    let (qx, qy) =
        mio_backend_win::region_to_physical(regions, region_id, x + w, y + h).unwrap_or((px, py));
    (px as f32, py as f32, (qx - px) as f32, (qy - py) as f32)
}

#[cfg(not(windows))]
fn to_physical_regions(
    _regions: &[Region],
    _region_id: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> (f32, f32, f32, f32) {
    (x, y, w, h)
}

fn seat_visual_config(config: &OverlayConfig) -> SeatVisualConfig {
    SeatVisualConfig {
        visible: config.visible,
        exclude_from_capture: config.exclude_from_capture,
        color: RgbaColor(config.rgba_color),
        cursor_style: cursor_style(config.cursor_style),
        badge_text: config.badge_text.clone(),
        theme: parse_seat_theme(&config.theme_json),
    }
}

/// Parses a per-seat cursor theme, falling back to `None` on invalid input.
fn parse_seat_theme(spec: &str) -> Option<CursorTheme> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    match CursorTheme::parse_spec(trimmed) {
        Ok(theme) => Some(theme),
        Err(err) => {
            tracing::warn!(%err, "invalid seat cursor theme spec; falling back to daemon default");
            None
        }
    }
}

/// Maps the wire cursor-style byte to a known cursor style.
fn cursor_style(raw: u8) -> CursorStyle {
    match raw {
        0 => CursorStyle::Arrow,
        1 => CursorStyle::Crosshair,
        2 => CursorStyle::PointerDot,
        3 => CursorStyle::Ring,
        _ => CursorStyle::Arrow,
    }
}

#[cfg(test)]
#[path = "overlay_bridge_tests.rs"]
mod tests;
