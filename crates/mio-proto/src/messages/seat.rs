//! Seat, target binding, and overlay messages (`0x0200-0x02FF`).

use crate::types::{DeliveryTier, KeymapFormat, LeaseMode, OverlayConfig, TargetKind};

// ---------------------------------------------------------------------------
// Seat, target binding & overlay opcodes (0x0200-0x02FF)
// ---------------------------------------------------------------------------

/// `CreateSeat` opcode.
pub const OP_CREATE_SEAT: u16 = 0x0201;
/// `SeatCreated` opcode.
pub const OP_SEAT_CREATED: u16 = 0x0202;
/// `DestroySeat` opcode.
pub const OP_DESTROY_SEAT: u16 = 0x0203;
/// `BindTarget` opcode.
pub const OP_BIND_TARGET: u16 = 0x0204;
/// `TargetBound` opcode.
pub const OP_TARGET_BOUND: u16 = 0x0205;
/// `ConfigureOverlay` opcode.
pub const OP_CONFIGURE_OVERLAY: u16 = 0x0206;
/// `OpenShmRing` opcode.
pub const OP_OPEN_SHM_RING: u16 = 0x0207;
/// `ShmRingReady` opcode.
pub const OP_SHM_RING_READY: u16 = 0x0208;

/// Request to create a new virtual input seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSeat {
    /// Workspace hosting the seat.
    pub workspace_id: u32,
    /// Human-readable seat label.
    pub label: String,
    /// Capability bitmask requested by the client.
    pub requested_caps: u64,
    /// Seat creation flags (`SEAT_FLAG_*`).
    pub flags: u32,
    /// Initial overlay configuration.
    pub overlay: OverlayConfig,
}

/// Response describing a newly created seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatCreated {
    /// Assigned seat handle.
    pub seat_id: u32,
    /// Capability bitmask granted to the seat.
    pub granted_caps: u64,
    /// Default delivery tier for the seat.
    pub default_tier: DeliveryTier,
    /// Format of `keymap_fd_or_bytes`.
    pub keymap_format: KeymapFormat,
    /// Keymap descriptor bytes or handle.
    pub keymap_fd_or_bytes: Vec<u8>,
}

/// Request to destroy a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestroySeat {
    /// Seat handle to destroy.
    pub seat_id: u32,
}

/// Request to bind a seat to a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindTarget {
    /// Seat handle.
    pub seat_id: u32,
    /// Kind of target reference.
    pub target_kind: TargetKind,
    /// Opaque target reference (window id, pid, CDP URL, etc.).
    pub target_ref: Vec<u8>,
    /// Lease mode requested.
    pub lease_mode: LeaseMode,
}

/// Response confirming a target binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetBound {
    /// Seat handle.
    pub seat_id: u32,
    /// Delivery tier resolved for the target.
    pub resolved_tier: DeliveryTier,
    /// Capabilities granted for the binding.
    pub granted_caps: u64,
    /// Assigned lease handle, or zero when no lease was granted.
    pub lease_id: u32,
}

/// Request to update a seat's overlay configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigureOverlay {
    /// Seat handle.
    pub seat_id: u32,
    /// New overlay configuration.
    pub overlay: OverlayConfig,
}

/// Request to establish a shared-memory input ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenShmRing {
    /// Seat handle.
    pub seat_id: u32,
    /// Requested ring capacity in records.
    pub capacity_entries: u32,
}

/// Response describing the established shared-memory ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShmRingReady {
    /// Seat handle.
    pub seat_id: u32,
    /// Pipe name or FD descriptor backing the ring.
    pub shm_descriptor: String,
    /// Total ring size in bytes.
    pub ring_bytes: u32,
    /// Platform event/signal handle used to wake the consumer.
    pub signal_handle: u64,
}
