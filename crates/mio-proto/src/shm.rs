//! Shared-memory fast data plane record layout.
//!
//! The fast data plane streams fixed 64-byte cache-line-aligned records from
//! the agent (producer) to the daemon (consumer). Control operations always
//! remain on the control plane.

use crate::input::{InputOp, KeyState, MouseButton, ScrollUnit};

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

impl ShmInputRecord {
    /// Converts this shared-memory record into a protocol [`InputOp`].
    ///
    /// Returns `None` if `op_tag` is unknown, any coordinate/delta float is
    /// non-finite, or an encoded enum value is invalid.
    ///
    /// Flag bit layouts:
    /// - `SHM_OP_POINTER_BUTTON`: low byte = [`MouseButton`] code, bit `0x0100`
    ///   = pressed (`KeyState::Down` if set, `KeyState::Up` if clear).
    /// - `SHM_OP_POINTER_SCROLL`: low byte = [`ScrollUnit`] code.
    /// - `SHM_OP_KEY_EVENT`: low byte = [`KeyState`] code, high byte
    ///   (`(flags >> 8) & 0xff`) = 8-bit USB HID modifier mask.
    #[must_use]
    pub fn to_input_op(&self) -> Option<InputOp> {
        match self.op_tag {
            SHM_OP_POINTER_MOVE_ABS => {
                if !self.x.is_finite() || !self.y.is_finite() {
                    return None;
                }
                Some(InputOp::PointerMoveAbs {
                    region_id: self.region_id,
                    x: self.x,
                    y: self.y,
                })
            }
            SHM_OP_POINTER_MOVE_REL => {
                if !self.x.is_finite() || !self.y.is_finite() {
                    return None;
                }
                Some(InputOp::PointerMoveRel {
                    dx: self.x,
                    dy: self.y,
                })
            }
            SHM_OP_POINTER_BUTTON => {
                let button = MouseButton::from_u16(self.flags & 0x00ff)?;
                let state = if self.flags & 0x0100 != 0 {
                    KeyState::Down
                } else {
                    KeyState::Up
                };
                Some(InputOp::PointerButton { button, state })
            }
            SHM_OP_POINTER_SCROLL => {
                if !self.dx.is_finite() || !self.dy.is_finite() {
                    return None;
                }
                let unit = ScrollUnit::from_u8((self.flags & 0xff) as u8)?;
                Some(InputOp::PointerScroll {
                    dx: self.dx,
                    dy: self.dy,
                    unit,
                })
            }
            SHM_OP_KEY_EVENT => {
                let state = KeyState::from_u8((self.flags & 0xff) as u8)?;
                let modifiers = (self.flags >> 8) & 0xff;
                Some(InputOp::KeyEvent {
                    usage: self.region_id,
                    state,
                    modifiers,
                })
            }
            _ => None,
        }
    }
}
