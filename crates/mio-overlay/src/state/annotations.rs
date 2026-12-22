//! Annotation mutation and expiry helpers for the overlay state store.

use std::time::Instant;

use super::OverlayStateStore;
use crate::model::Annotation;

impl OverlayStateStore {
    /// Removes only annotations belonging to `seat_id`, returning how many were removed.
    pub fn clear_seat_annotations(&self, seat_id: u32) -> usize {
        let mut removed = 0;
        self.mutate(|snapshot| {
            let before = snapshot.annotations.len();
            snapshot.annotations.retain(|a| a.seat_id != seat_id);
            removed = before - snapshot.annotations.len();
            removed > 0
        });
        removed
    }

    /// Adds a transient annotation.
    pub fn add_annotation(&self, annotation: Annotation) {
        self.mutate(|snapshot| {
            snapshot.annotations.push(annotation);
            true
        });
    }

    /// Removes annotations and teleport trails whose deadline is at or before `now`.
    pub fn prune_expired(&self, now: Instant) -> usize {
        // Fast path: most 60 Hz ticks have nothing to expire and never lock the writer.
        {
            let snapshot = self.snapshot.read();
            let any_expired = snapshot.annotations.iter().any(|a| a.expires_at <= now)
                || snapshot.trails.iter().any(|t| t.expires_at <= now);
            if !any_expired {
                return 0;
            }
        }
        let mut removed = 0;
        self.mutate(|snapshot| {
            let before = snapshot.annotations.len() + snapshot.trails.len();
            snapshot.annotations.retain(|a| a.expires_at > now);
            snapshot.trails.retain(|t| t.expires_at > now);
            removed = before - (snapshot.annotations.len() + snapshot.trails.len());
            removed > 0
        });
        removed
    }
}
