//! Automatic teleport detection and fading trail lifecycle helpers.

use std::time::{Duration, Instant};

use super::OverlayStateStore;
use crate::model::{SeatCursorState, TeleportTrail};

const TELEPORT_THRESHOLD_PX: f32 = 48.0;
const TELEPORT_TTL_MS: u64 = 250;
const MAX_TRAILS: usize = 64;

/// Appends a fading trail when a visible cursor jumps at least the teleport threshold.
pub(super) fn maybe_push(
    trails: &mut Vec<TeleportTrail>,
    cursor: &SeatCursorState,
    new_x: f32,
    new_y: f32,
    now: Instant,
) {
    let (old_x, old_y) = (cursor.x, cursor.y);
    if !cursor.config.visible || (old_x == 0.0 && old_y == 0.0) {
        return;
    }
    if (new_x - old_x).hypot(new_y - old_y) < TELEPORT_THRESHOLD_PX {
        return;
    }
    if trails.len() >= MAX_TRAILS {
        trails.remove(0);
    }
    trails.push(TeleportTrail {
        seat_id: cursor.seat_id,
        from_x: old_x,
        from_y: old_y,
        to_x: new_x,
        to_y: new_y,
        color: cursor.config.color,
        created_at: now,
        expires_at: now + Duration::from_millis(TELEPORT_TTL_MS),
    });
}

impl OverlayStateStore {
    /// Reports whether fading teleport trails still need animation frames.
    #[must_use]
    pub fn has_active_animations(&self) -> bool {
        !self.snapshot.read().trails.is_empty()
    }
}
