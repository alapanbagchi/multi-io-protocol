//! `#[repr(C)]` types shared across the MIO C ABI boundary.

use std::ffi::c_char;

pub use crate::capture::MioCaptureFrame;

/// Opaque client handle wrapping the native Rust client.
#[repr(C)]
#[derive(Debug)]
pub struct MioClient {
    pub(crate) inner: mio_client::MioClient,
}

/// Configuration for opening a MIO session.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MioHelloConfig {
    /// Null-terminated UTF-8 client name.
    pub client_name: *const c_char,
    /// Capability bitmask requested during handshake.
    pub requested_caps: u64,
    /// Requested heartbeat interval in milliseconds.
    pub heartbeat_ms: u32,
    /// Nullable NUL-terminated UTF-8 local auth token (`NULL`/empty = none).
    pub auth_token: *const c_char,
}

/// Configuration for creating a virtual input seat.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MioSeatConfig {
    /// Null-terminated UTF-8 seat label.
    pub label: *const c_char,
    /// Capability bitmask requested for the seat.
    pub requested_caps: u64,
    /// Seat creation flags (`SEAT_FLAG_*`).
    pub flags: u32,
    /// Whether the seat overlay cursor is visible.
    pub overlay_visible: bool,
    /// Whether the overlay is excluded from screen capture.
    pub exclude_from_capture: bool,
    /// Packed `0xRRGGBBAA` overlay cursor color.
    pub rgba_color: u32,
    /// Cursor style identifier.
    pub cursor_style: u8,
    /// Null-terminated UTF-8 badge text.
    pub badge_text: *const c_char,
    /// Nullable preset name or JSON cursor theme (`NULL`/empty = daemon default).
    pub theme_json: *const c_char,
}

/// Configuration for dynamically updating an existing seat's overlay.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MioOverlayConfig {
    /// Whether the overlay cursor is visible.
    pub visible: bool,
    /// Whether the overlay is excluded from screen capture.
    pub exclude_from_capture: bool,
    /// Packed `0xRRGGBBAA` overlay cursor color.
    pub rgba_color: u32,
    /// Cursor style identifier.
    pub cursor_style: u8,
    /// Null-terminated UTF-8 badge text.
    pub badge_text: *const c_char,
    /// Nullable preset name or JSON cursor theme (`NULL`/empty = daemon default).
    pub theme_json: *const c_char,
}

/// Discriminant for a flat [`MioInputOp`] operation.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MioInputOpKind {
    /// Absolute pointer position inside a region.
    PointerMoveAbs = 1,
    /// Relative pointer motion delta.
    PointerMoveRel = 2,
    /// Mouse button press/release.
    PointerButton = 3,
    /// Scroll wheel or pixel scroll.
    PointerScroll = 4,
    /// Direct multi-contact touch/pen input.
    TouchContact = 5,
    /// Physical USB HID key event.
    KeyEvent = 6,
    /// Layout-independent UTF-8 text commit.
    TextCommit = 7,
    /// Accessibility / CDP semantic action.
    SemanticAction = 8,
}

impl MioInputOpKind {
    /// Parses a raw wire/FFI discriminant.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::PointerMoveAbs),
            2 => Some(Self::PointerMoveRel),
            3 => Some(Self::PointerButton),
            4 => Some(Self::PointerScroll),
            5 => Some(Self::TouchContact),
            6 => Some(Self::KeyEvent),
            7 => Some(Self::TextCommit),
            8 => Some(Self::SemanticAction),
            _ => None,
        }
    }

    /// Returns the raw discriminant.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Flat input operation passed to [`mio_submit_frame`](crate::api::mio_submit_frame).
///
/// Field interpretation depends on `kind`:
/// * `PointerMoveAbs`: `region_id`, `x`, `y`.
/// * `PointerMoveRel`: `x` (dx), `y` (dy).
/// * `PointerButton`: `code` (button), `state` (`0 = up`, `1 = down`).
/// * `PointerScroll`: `x` (dx), `y` (dy), `state` (unit: `0 = lines`, `1 = pixels`).
/// * `TouchContact`: `code` (contact id), `state` (phase), `region_id`, `x`, `y`,
///   `modifiers` (pressure).
/// * `KeyEvent`: `code` (HID usage), `state`, `modifiers`.
/// * `TextCommit`: `text` (NUL-terminated UTF-8), `state` (mode: `0 = append`,
///   `1 = replace`).
/// * `SemanticAction`: `text` (optional NUL-terminated UTF-8 locator),
///   `state` (`SemanticActionKind`: `1 = invoke`, `2 = focus`,
///   `3 = scroll_into_view`, `4 = toggle`, `5 = select`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MioInputOp {
    /// Operation kind selector (see [`MioInputOpKind`]).
    pub kind: u8,
    /// Target region handle where applicable.
    pub region_id: u32,
    /// X coordinate, dx delta, or generic first float argument.
    pub x: f32,
    /// Y coordinate, dy delta, or generic second float argument.
    pub y: f32,
    /// Button id, contact id, HID usage code, or generic integer argument.
    pub code: u32,
    /// State, phase, unit, or text commit mode.
    pub state: u8,
    /// Modifier bitmask or touch pressure.
    pub modifiers: u16,
    /// Optional UTF-8 text pointer (required for `TextCommit`).
    pub text: *const c_char,
}

/// Kind of asynchronous event written to [`MioEvent`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MioEventKind {
    /// No event available (timeout or non-event message).
    #[default]
    None = 0,
    /// Physical human input activity observed.
    HumanActivity = 1,
    /// Seat must yield to the human.
    SeatYield = 2,
    /// Yielded seat may resume.
    SeatResume = 3,
    /// Delivery tier for a target changed.
    DeliveryTierChanged = 4,
    /// Target blocked by policy guard.
    PolicyBlocked = 5,
    /// Global emergency stop triggered.
    EmergencyStop = 6,
}

impl MioEventKind {
    /// Parses a raw discriminant.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::None),
            1 => Some(Self::HumanActivity),
            2 => Some(Self::SeatYield),
            3 => Some(Self::SeatResume),
            4 => Some(Self::DeliveryTierChanged),
            5 => Some(Self::PolicyBlocked),
            6 => Some(Self::EmergencyStop),
            _ => None,
        }
    }

    /// Returns the raw discriminant.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Flat event representation returned by `mio_poll_event`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct MioEvent {
    /// Event discriminator (see [`MioEventKind`]).
    pub kind: u8,
    /// Seat associated with the event, when applicable.
    pub seat_id: u32,
    /// Workspace associated with the event, when applicable.
    pub workspace_id: u32,
    /// Target window identifier, when applicable.
    pub window_id: u64,
    /// Event-specific code (activity kind, yield reason, tier, or policy reason).
    pub code: u32,
    /// Logical X coordinate for positional events.
    pub x: f32,
    /// Logical Y coordinate for positional events.
    pub y: f32,
}

/// Acknowledgement for an applied input frame.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MioFrameAck {
    /// Seat handle.
    pub seat_id: u32,
    /// Acknowledged frame sequence number.
    pub frame_seq: u32,
    /// Delivery tier used to apply the frame.
    pub applied_tier: u8,
    /// Processing latency in microseconds.
    pub latency_us: u32,
    /// Protocol status code (`0` = OK).
    pub status: u16,
}
