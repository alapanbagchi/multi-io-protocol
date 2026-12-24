#![forbid(unsafe_code)]
//! Lock-efficient, Arc-swapped snapshot store for overlay state.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::RwLock;

use crate::model::{OverlaySnapshot, SeatCursorState};
use crate::theme::CursorTheme;

mod annotations;
mod teleport;

/// Thread-safe publisher of immutable overlay snapshots.
///
/// Writers serialize on the snapshot write lock and publish a new `Arc`.
/// Renderers clone the current `Arc` under a brief read lock, so animation
/// frames never contend with input dispatch beyond an atomic Arc increment.
#[derive(Debug)]
pub struct OverlayStateStore {
    snapshot: RwLock<Arc<OverlaySnapshot>>,
    generation: AtomicU64,
    capture_exclusion_override: AtomicBool,
}

impl Default for OverlayStateStore {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayStateStore {
    /// Creates an empty store at generation zero.
    #[must_use]
    pub fn new() -> Self {
        Self {
            snapshot: RwLock::new(Arc::new(OverlaySnapshot::default())),
            generation: AtomicU64::new(0),
            capture_exclusion_override: AtomicBool::new(false),
        }
    }

    /// Inserts or replaces a seat cursor and republishes the snapshot.
    pub fn upsert_seat(&self, seat: SeatCursorState) {
        self.mutate(|snapshot| {
            if let Some(existing) = snapshot
                .cursors
                .iter_mut()
                .find(|c| c.seat_id == seat.seat_id)
            {
                *existing = seat;
            } else {
                snapshot.cursors.push(seat);
            }
            true
        });
    }

    /// Updates a seat's cursor coordinates. Returns `false` if the seat is unknown.
    pub fn update_cursor_pos(&self, seat_id: u32, x: f32, y: f32) -> bool {
        self.mutate(|snapshot| {
            let Some(seat) = snapshot.cursors.iter_mut().find(|c| c.seat_id == seat_id) else {
                return false;
            };
            let now = Instant::now();
            teleport::maybe_push(&mut snapshot.trails, seat, x, y, now);
            seat.x = x;
            seat.y = y;
            true
        })
    }

    /// Atomically updates a seat's position and pressed-buttons mask.
    pub fn update_cursor_state(&self, seat_id: u32, x: f32, y: f32, pressed_buttons: u32) -> bool {
        self.mutate(|snapshot| {
            let Some(seat) = snapshot.cursors.iter_mut().find(|c| c.seat_id == seat_id) else {
                return false;
            };
            let now = Instant::now();
            teleport::maybe_push(&mut snapshot.trails, seat, x, y, now);
            seat.x = x;
            seat.y = y;
            seat.pressed_buttons = pressed_buttons;
            true
        })
    }

    /// Updates the yielded / policy-blocked flags for a seat.
    pub fn update_seat_flags(&self, seat_id: u32, yielded: bool, policy_blocked: bool) -> bool {
        self.mutate(|snapshot| {
            if let Some(seat) = snapshot.cursors.iter_mut().find(|c| c.seat_id == seat_id) {
                seat.yielded = yielded;
                seat.policy_blocked = policy_blocked;
                true
            } else {
                false
            }
        })
    }

    /// Replaces the default cursor theme used by seats without a per-seat override.
    pub fn set_default_theme(&self, theme: CursorTheme) {
        self.mutate(|snapshot| {
            snapshot.default_theme = theme;
            true
        });
    }

    /// Sets or clears a per-seat cursor theme override. Returns `false` if the seat is unknown.
    pub fn set_seat_theme(&self, seat_id: u32, theme: Option<CursorTheme>) -> bool {
        self.mutate(|snapshot| {
            if let Some(seat) = snapshot.cursors.iter_mut().find(|c| c.seat_id == seat_id) {
                seat.config.theme = theme;
                true
            } else {
                false
            }
        })
    }

    /// Toggles global visibility for all rendered cursors, trails, and annotations.
    pub fn set_global_visible(&self, visible: bool) {
        self.mutate(|snapshot| {
            if snapshot.global_visible == visible {
                return false;
            }
            snapshot.global_visible = visible;
            true
        });
    }

    /// Returns whether the overlay is globally visible.
    #[must_use]
    pub fn is_global_visible(&self) -> bool {
        self.snapshot.read().global_visible
    }

    /// Removes a seat cursor and all of that seat's annotations and trails.
    ///
    /// Returns `true` if a cursor, annotation, or trail was removed.
    pub fn remove_seat(&self, seat_id: u32) -> bool {
        self.mutate(|snapshot| {
            let before =
                snapshot.cursors.len() + snapshot.annotations.len() + snapshot.trails.len();
            snapshot.cursors.retain(|c| c.seat_id != seat_id);
            snapshot.annotations.retain(|a| a.seat_id != seat_id);
            snapshot.trails.retain(|t| t.seat_id != seat_id);
            before != snapshot.cursors.len() + snapshot.annotations.len() + snapshot.trails.len()
        })
    }

    /// Removes all annotations and returns how many were removed.
    pub fn clear_annotations(&self) -> usize {
        let mut removed = 0;
        self.mutate(|snapshot| {
            removed = snapshot.annotations.len();
            snapshot.annotations.clear();
            removed > 0
        });
        removed
    }

    /// Clears every cursor, annotation, and teleport trail.
    pub fn clear_all(&self) {
        self.mutate(|snapshot| {
            let changed = !snapshot.cursors.is_empty()
                || !snapshot.annotations.is_empty()
                || !snapshot.trails.is_empty();
            snapshot.cursors.clear();
            snapshot.annotations.clear();
            snapshot.trails.clear();
            changed
        });
    }

    /// Forces capture exclusion on or off independently of seat configuration.
    pub fn set_capture_exclusion(&self, exclude: bool) {
        self.capture_exclusion_override
            .store(exclude, Ordering::SeqCst);
        self.mutate(|_| true);
    }

    /// Returns the current immutable snapshot.
    #[must_use]
    pub fn snapshot(&self) -> Arc<OverlaySnapshot> {
        Arc::clone(&self.snapshot.read())
    }

    /// Returns the latest published generation counter.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Applies `update` under the write lock, bumping generation only on change.
    fn mutate(&self, update: impl FnOnce(&mut OverlaySnapshot) -> bool) -> bool {
        let generation = &self.generation;
        let mut guard = self.snapshot.write();
        let snapshot = Arc::make_mut(&mut guard);
        let changed = update(snapshot);
        if changed {
            let override_enabled = self.capture_exclusion_override.load(Ordering::SeqCst);
            snapshot.exclude_from_capture = override_enabled
                || snapshot
                    .cursors
                    .iter()
                    .any(|c| c.config.exclude_from_capture);
            let next = generation.fetch_add(1, Ordering::SeqCst) + 1;
            snapshot.generation = next;
        }
        changed
    }
}
