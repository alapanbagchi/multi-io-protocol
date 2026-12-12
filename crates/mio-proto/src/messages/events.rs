//! Input frame, arbitration, safety, and telemetry event messages.

use crate::input::InputFrame;
use crate::types::{DeliveryTier, HumanActivityKind, PolicyReason, TierChangeReason, YieldReason};

// ---------------------------------------------------------------------------
// Input frame opcodes (0x0300-0x03FF)
// ---------------------------------------------------------------------------

/// `SubmitFrame` opcode.
pub const OP_SUBMIT_FRAME: u16 = 0x0301;
/// `FrameAck` opcode.
pub const OP_FRAME_ACK: u16 = 0x0302;

// ---------------------------------------------------------------------------
// Arbitration, safety & telemetry event opcodes (0x0400-0x04FF)
// ---------------------------------------------------------------------------

/// `HumanActivity` opcode.
pub const OP_HUMAN_ACTIVITY: u16 = 0x0401;
/// `SeatYield` opcode.
pub const OP_SEAT_YIELD: u16 = 0x0402;
/// `SeatResume` opcode.
pub const OP_SEAT_RESUME: u16 = 0x0403;
/// `DeliveryTierChanged` opcode.
pub const OP_DELIVERY_TIER_CHANGED: u16 = 0x0404;
/// `PolicyBlocked` opcode.
pub const OP_POLICY_BLOCKED: u16 = 0x0405;
/// `EmergencyStop` opcode.
pub const OP_EMERGENCY_STOP: u16 = 0x0406;
/// `ResumeEmergencyStop` opcode.
pub const OP_RESUME_EMERGENCY_STOP: u16 = 0x0407;

/// Request to submit one atomic input frame.
#[derive(Debug, Clone, PartialEq)]
pub struct SubmitFrame {
    /// Input frame contents.
    pub frame: InputFrame,
}

/// Acknowledgement of an applied input frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameAck {
    /// Seat handle.
    pub seat_id: u32,
    /// Acknowledged frame sequence number.
    pub frame_seq: u32,
    /// Tier used to apply the frame.
    pub applied_tier: DeliveryTier,
    /// Processing latency in microseconds.
    pub latency_us: u32,
    /// Status code (`0` = OK).
    pub status: u16,
}

/// Telemetry event reporting physical human input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumanActivity {
    /// Workspace where activity occurred.
    pub workspace_id: u32,
    /// Kind of activity.
    pub kind: HumanActivityKind,
    /// Region of the activity.
    pub region_id: u32,
    /// Logical X coordinate.
    pub x: f32,
    /// Logical Y coordinate.
    pub y: f32,
}

/// Event notifying a seat that it must yield to the human.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatYield {
    /// Seat being yielded.
    pub seat_id: u32,
    /// Why the seat was yielded.
    pub reason: YieldReason,
    /// Earliest automatic resume delay in milliseconds.
    pub resume_after_ms: u32,
}

/// Event permitting a yielded seat to resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatResume {
    /// Seat permitted to resume.
    pub seat_id: u32,
}

/// Event notifying that a target's delivery tier changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryTierChanged {
    /// Affected seat.
    pub seat_id: u32,
    /// Target window identifier.
    pub window_id: u64,
    /// Newly resolved delivery tier.
    pub new_tier: DeliveryTier,
    /// Why the tier changed.
    pub reason: TierChangeReason,
}

/// Event notifying that a target is blocked by policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyBlocked {
    /// Affected seat.
    pub seat_id: u32,
    /// Target window identifier.
    pub window_id: u64,
    /// Policy reason.
    pub policy_reason: PolicyReason,
}
