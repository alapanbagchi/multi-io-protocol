//! Protocol-wide constants, limits, and bitmask definitions.
//!
//! Values in this module are fixed by `docs/protocol-spec.md` (v0.1-draft).

/// Wire magic constant (`"MI"` in big-endian ASCII).
pub const MAGIC: u16 = 0x4D49;

/// Protocol major version (0 for the draft protocol).
pub const VER_MAJOR: u8 = 0;

/// Protocol minor version.
pub const VER_MINOR: u8 = 1;

/// Fixed size in bytes of the wire envelope header.
pub const HEADER_LEN: usize = 24;

/// Hard upper bound on a single message payload (1 MiB).
pub const MAX_PAYLOAD_LEN: u32 = 1_048_576;

/// Maximum number of input operations in one atomic frame.
pub const MAX_OPS_PER_FRAME: usize = 64;

/// Maximum UTF-8 byte length of a `TextCommit` payload.
pub const MAX_TEXT_COMMIT_BYTES: usize = 4096;

/// Maximum UTF-8 byte length of an overlay theme preset or JSON spec.
pub const MAX_THEME_JSON_BYTES: usize = 8192;

/// Maximum number of UI elements returned by a semantic tree inspection.
pub const MAX_INSPECT_ELEMENTS: u16 = 512;

/// Maximum accessibility-tree depth explored by a semantic inspection.
pub const MAX_INSPECT_DEPTH: u8 = 24;

/// Maximum byte length of a `CaptureFrame` image payload (safely inside
/// [`MAX_PAYLOAD_LEN`]).
pub const MAX_CAPTURE_BYTES: usize = 950_000;

/// Default record capacity for a newly opened shared-memory ring.
pub const DEFAULT_SHM_CAPACITY: u32 = 256;

/// Maximum supported record capacity for a shared-memory ring.
pub const MAX_SHM_CAPACITY: u32 = 4096;

/// Magic constant stored in [`crate::shm::ShmRingHeader::magic`] (`"MIOS"`).
pub const SHM_MAGIC: u32 = 0x4D49_4F53;

// ---------------------------------------------------------------------------
// Semantic UI pattern bitmask
// ---------------------------------------------------------------------------

/// Element supports the UIA Invoke / accessibility press pattern.
pub const UI_PATTERN_INVOKE: u32 = 1 << 0;
/// Element supports value get/set.
pub const UI_PATTERN_VALUE: u32 = 1 << 1;
/// Element supports toggle state changes.
pub const UI_PATTERN_TOGGLE: u32 = 1 << 2;
/// Element supports selection.
pub const UI_PATTERN_SELECT: u32 = 1 << 3;
/// Element supports scrolling.
pub const UI_PATTERN_SCROLL: u32 = 1 << 4;

/// Reserved handle value meaning "no object".
pub const INVALID_ID: u32 = 0;

/// Identifier of the always-present shared desktop workspace.
pub const SHARED_DESKTOP_WORKSPACE_ID: u32 = 1;

/// Default Windows named-pipe endpoint.
pub const DEFAULT_WINDOWS_PIPE: &str = r"\\.\pipe\mio-daemon-v0";

/// Default heartbeat interval in milliseconds.
pub const DEFAULT_HEARTBEAT_MS: u32 = 2000;

// ---------------------------------------------------------------------------
// Envelope flags (Section 3.1)
// ---------------------------------------------------------------------------

/// The sender expects an acknowledgement for this message.
pub const FLAG_EXPECT_ACK: u16 = 0x0001;
/// This message is a response to an earlier request.
pub const FLAG_IS_RESPONSE: u16 = 0x0002;
/// This message is an asynchronous daemon event.
pub const FLAG_IS_EVENT: u16 = 0x0004;
/// This message should be dispatched ahead of normal traffic.
pub const FLAG_HIGH_PRIORITY: u16 = 0x0008;

// ---------------------------------------------------------------------------
// Seat capability bitmask (Section 4.3)
// ---------------------------------------------------------------------------

/// Absolute pointer positioning.
pub const CAP_POINTER_ABS: u64 = 1 << 0;
/// Relative pointer deltas.
pub const CAP_POINTER_REL: u64 = 1 << 1;
/// Multi-contact touch/pen pointer IDs.
pub const CAP_MULTI_TOUCH: u64 = 1 << 2;
/// Physical keycode press/release (shortcuts, modifiers).
pub const CAP_KEYBOARD_RAW: u64 = 1 << 3;
/// Direct UTF-8 text insertion (layout-independent).
pub const CAP_TEXT_COMMIT: u64 = 1 << 4;
/// Accessibility / UIA / AX / CDP element actions.
pub const CAP_SEMANTIC_UI: u64 = 1 << 5;
/// Dedicated rendered cursor + label + annotations.
pub const CAP_OVERLAY: u64 = 1 << 6;
/// Overlay can be hidden from screen capture.
pub const CAP_CAPTURE_EXCLUDE: u64 = 1 << 7;
/// Can type/click concurrently with another active seat.
pub const CAP_TRUE_CONCURRENT_FOCUS: u64 = 1 << 8;

/// All capability bits defined by this protocol version.
pub const CAP_ALL: u64 = CAP_POINTER_ABS
    | CAP_POINTER_REL
    | CAP_MULTI_TOUCH
    | CAP_KEYBOARD_RAW
    | CAP_TEXT_COMMIT
    | CAP_SEMANTIC_UI
    | CAP_OVERLAY
    | CAP_CAPTURE_EXCLUDE
    | CAP_TRUE_CONCURRENT_FOCUS;

// ---------------------------------------------------------------------------
// Seat creation flags
// ---------------------------------------------------------------------------

/// Seat opts in to the cooperative serialized foreground fallback (tier 4).
pub const SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK: u32 = 1 << 0;
/// Seat requires true concurrent focus and must not be silently serialized.
pub const SEAT_FLAG_REQUIRE_CONCURRENT_FOCUS: u32 = 1 << 1;
/// Seat automatically resumes after the human idle threshold elapses.
pub const SEAT_FLAG_AUTO_RESUME: u32 = 1 << 2;

// ---------------------------------------------------------------------------
// Region flags (Section 4.2)
// ---------------------------------------------------------------------------

/// The region is the workspace's primary output.
pub const REGION_FLAG_PRIMARY: u32 = 0x1;
/// The region is a virtual/headless display.
pub const REGION_FLAG_VIRTUAL: u32 = 0x2;
/// The region is available for capture streaming.
pub const REGION_FLAG_CAPTURE_AVAILABLE: u32 = 0x4;
