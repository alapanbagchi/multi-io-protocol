//! Shared-memory fast data plane record layout.
//!
//! The fast data plane streams fixed 64-byte cache-line-aligned records from
//! the agent (producer) to the daemon (consumer). Control operations always
//! remain on the control plane.

/// Fixed 64-byte record for the negotiated SPSC shared-memory ring.
///
/// Fields are laid out for cache-line isolation: each record occupies exactly
/// one 64-byte line and carries the opcode tag, seat/frame identity, primary
/// coordinates/deltas, and a monotonic timestamp.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShmInputRecord {
    /// Input operation tag (see Section 6.4).
    pub op_tag: u16,
    /// Operation-specific flags.
    pub flags: u16,
    /// Seat the record targets.
    pub seat_id: u32,
    /// Monotonic frame sequence number.
    pub frame_seq: u32,
    /// Target region handle (for absolute/touch operations).
    pub region_id: u32,
    /// Primary X coordinate or delta.
    pub x: f32,
    /// Primary Y coordinate or delta.
    pub y: f32,
    /// Secondary delta X (scroll) or unused.
    pub dx: f32,
    /// Secondary delta Y (scroll) or unused.
    pub dy: f32,
    /// Monotonic timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Ring-local monotonic record sequence number.
    pub sequence: u64,
    /// Reserved bytes for future extension; must be zeroed by producers.
    pub reserved: [u8; 16],
}

const _: () = assert!(core::mem::size_of::<ShmInputRecord>() == 64);
const _: () = assert!(core::mem::align_of::<ShmInputRecord>() == 64);

/// Fixed 64-byte header preceding records in the SPSC shared-memory ring.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShmRingHeader {
    /// Magic value, must equal [`crate::constants::SHM_MAGIC`].
    pub magic: u32,
    /// Ring layout version.
    pub version: u32,
    /// Power-of-two record count.
    pub capacity: u32,
    /// Seat owning this ring.
    pub seat_id: u32,
    /// Producer write cursor.
    pub write_idx: u32,
    /// Consumer read cursor.
    pub read_idx: u32,
    /// Number of records dropped by the producer.
    pub dropped: u32,
    /// Ring status flags.
    pub flags: u32,
    /// Reserved bytes for future extension; must be zeroed by producers.
    pub reserved: [u8; 32],
}

const _: () = assert!(core::mem::size_of::<ShmRingHeader>() == 64);
const _: () = assert!(core::mem::align_of::<ShmRingHeader>() == 64);

/// Total byte size of a ring with `capacity` 64-byte records plus its header.
///
/// Returns `None` when `64 + capacity * 64` overflows a `u32`.
#[must_use]
pub const fn shm_ring_total_bytes(capacity: u32) -> Option<u32> {
    let records = match capacity.checked_mul(64) {
        Some(bytes) => bytes,
        None => return None,
    };
    records.checked_add(64)
}

/// Shared-memory record op tag: absolute pointer move.
pub const SHM_OP_POINTER_MOVE_ABS: u16 = 1;
/// Shared-memory record op tag: relative pointer move.
pub const SHM_OP_POINTER_MOVE_REL: u16 = 2;
/// Shared-memory record op tag: pointer button press/release.
pub const SHM_OP_POINTER_BUTTON: u16 = 3;
/// Shared-memory record op tag: pointer scroll.
pub const SHM_OP_POINTER_SCROLL: u16 = 4;
/// Shared-memory record op tag: keyboard event.
pub const SHM_OP_KEY_EVENT: u16 = 6;
