//! Overlay sink abstraction and no-op implementation.

use mio_proto::{AnnotationKind, OverlayConfig};

/// Parameters describing a transient visual annotation on the overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayAnnotation<'a> {
    /// Seat emitting the annotation.
    pub seat_id: u32,
    /// Display region in which coordinates are expressed.
    pub region_id: u32,
    /// Visual annotation kind.
    pub kind: AnnotationKind,
    /// Logical X coordinate.
    pub x: f32,
    /// Logical Y coordinate.
    pub y: f32,
    /// Logical width.
    pub w: f32,
    /// Logical height.
    pub h: f32,
    /// Time-to-live in milliseconds.
    pub ttl_ms: u32,
    /// Optional label text.
    pub text: &'a str,
}

/// Sink for cursor, status, and annotation overlay updates.
pub trait OverlaySink: Send + Sync {
    /// Creates or updates a seat's overlay configuration.
    fn upsert_seat(&self, seat_id: u32, config: &OverlayConfig);
    /// Updates the seat's rendered cursor position and button mask.
    fn update_cursor(&self, seat_id: u32, region_id: u32, x: f32, y: f32, buttons: u32);
    /// Updates the seat's yielded/policy-blocked visual status.
    fn update_status(&self, seat_id: u32, yielded: bool, policy_blocked: bool);
    /// Adds a transient annotation cue.
    fn annotate(&self, annotation: OverlayAnnotation<'_>);
    /// Removes a seat's overlay cursor and annotations.
    fn remove_seat(&self, seat_id: u32);
    /// Clears every rendered overlay.
    fn clear_all(&self);
}

/// Overlay sink that discards all updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopOverlaySink;

impl OverlaySink for NoopOverlaySink {
    fn upsert_seat(&self, _seat_id: u32, _config: &OverlayConfig) {}
    fn update_cursor(&self, _seat_id: u32, _region_id: u32, _x: f32, _y: f32, _buttons: u32) {}
    fn update_status(&self, _seat_id: u32, _yielded: bool, _policy_blocked: bool) {}
    fn annotate(&self, _annotation: OverlayAnnotation<'_>) {}
    fn remove_seat(&self, _seat_id: u32) {}
    fn clear_all(&self) {}
}
