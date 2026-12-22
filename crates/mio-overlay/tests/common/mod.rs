#![allow(dead_code)]
//! Shared fixtures for overlay integration tests.

use std::time::Instant;

use mio_overlay::{Annotation, AnnotationKind, RgbaColor, SeatCursorState, SeatVisualConfig};

pub(crate) fn seat(seat_id: u32) -> SeatCursorState {
    SeatCursorState {
        seat_id,
        x: 10.0,
        y: 20.0,
        pressed_buttons: 0,
        yielded: false,
        policy_blocked: false,
        config: SeatVisualConfig {
            badge_text: format!("seat-{seat_id}"),
            ..SeatVisualConfig::default()
        },
    }
}

pub(crate) fn annotation(expires_at: Instant) -> Annotation {
    annotation_for(1, expires_at)
}

pub(crate) fn annotation_for(seat_id: u32, expires_at: Instant) -> Annotation {
    Annotation {
        seat_id,
        kind: AnnotationKind::HighlightRect,
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 50.0,
        color: RgbaColor::from_rgba(255, 128, 0, 255),
        text: "focus".to_string(),
        expires_at,
    }
}
