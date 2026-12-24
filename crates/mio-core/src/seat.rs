//! Seat lifecycle and mutable per-seat runtime state.

use mio_proto::{DeliveryTier, OverlayConfig};

use crate::backend::BoundTarget;
use crate::dead_man::DeadManTracker;
use crate::rate_limit::SeatRateLimiter;

/// Lifecycle states of a MIO seat.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeatLifecycle {
    /// Seat was created but has not yet become active.
    Created = 0,
    /// Seat is actively dispatching input.
    Active = 1,
    /// Seat is yielded to the human user.
    Yielded = 2,
    /// Seat is bound to a policy-blocked target.
    PolicyBlocked = 3,
}

/// Initialization parameters for constructing a [`SeatState`].
#[derive(Debug)]
pub struct SeatInit {
    /// Seat handle.
    pub seat_id: u32,
    /// Owning session handle.
    pub session_id: u32,
    /// Workspace hosting the seat.
    pub workspace_id: u32,
    /// Human-readable label.
    pub label: String,
    /// Capability bitmask granted at seat creation.
    pub granted_caps: u64,
    /// Seat creation flags (`SEAT_FLAG_*`).
    pub flags: u32,
    /// Overlay configuration.
    pub overlay: OverlayConfig,
    /// Default delivery tier for the seat's workspace.
    pub default_tier: DeliveryTier,
    /// Per-seat rate limiter.
    pub rate_limiter: SeatRateLimiter,
}

/// Complete runtime state for one virtual input seat.
#[derive(Debug)]
pub struct SeatState {
    /// Seat handle.
    pub seat_id: u32,
    /// Owning session handle.
    pub session_id: u32,
    /// Workspace hosting the seat.
    pub workspace_id: u32,
    /// Human-readable label.
    pub label: String,
    /// Capability bitmask granted at seat creation (preserved across rebinds).
    pub base_caps: u64,
    /// Effective capability bitmask granted for the current binding.
    pub granted_caps: u64,
    /// Seat creation flags (`SEAT_FLAG_*`).
    pub flags: u32,
    /// Overlay configuration.
    pub overlay: OverlayConfig,
    /// Current lifecycle state.
    pub lifecycle: SeatLifecycle,
    /// Currently bound target, if any.
    pub bound_target: Option<BoundTarget>,
    /// Delivery tier resolved for the current target.
    pub resolved_tier: DeliveryTier,
    /// Lease handle held for the bound target, or zero.
    pub lease_id: u32,
    /// Current pointer region identifier.
    pub cursor_region_id: u32,
    /// Current logical pointer X.
    pub cursor_x: f32,
    /// Current logical pointer Y.
    pub cursor_y: f32,
    /// Held key/button/touch tracker.
    pub dead_man: DeadManTracker,
    /// Per-seat rate limiter.
    pub rate_limiter: SeatRateLimiter,
}

impl SeatState {
    /// Creates a new seat in the `Created` lifecycle state.
    #[must_use]
    pub fn new(init: SeatInit) -> Self {
        Self {
            seat_id: init.seat_id,
            session_id: init.session_id,
            workspace_id: init.workspace_id,
            label: init.label,
            base_caps: init.granted_caps,
            granted_caps: init.granted_caps,
            flags: init.flags,
            overlay: init.overlay,
            lifecycle: SeatLifecycle::Created,
            bound_target: None,
            resolved_tier: init.default_tier,
            lease_id: 0,
            cursor_region_id: 0,
            cursor_x: 0.0,
            cursor_y: 0.0,
            dead_man: DeadManTracker::new(),
            rate_limiter: init.rate_limiter,
        }
    }
}
