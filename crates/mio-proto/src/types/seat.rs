//! Seat delivery, target binding, overlay, and keymap data types.

/// Delivery guarantee negotiated for a seat/target pair.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeliveryTier {
    /// OS compositor natively provides independent focus per seat.
    NativeMultiSeat = 1,
    /// Accessibility / UIA / AX / CDP direct delivery.
    SemanticDirect = 2,
    /// Synthetic multi-pointer plus targeted window messages.
    SyntheticPointer = 3,
    /// Micro-serialized foreground injection gated by the arbitrator.
    CooperativeSerialized = 4,
    /// Target is protected; all input is dropped.
    BlockedByPolicy = 5,
}

impl DeliveryTier {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::NativeMultiSeat),
            2 => Some(Self::SemanticDirect),
            3 => Some(Self::SyntheticPointer),
            4 => Some(Self::CooperativeSerialized),
            5 => Some(Self::BlockedByPolicy),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Kind of target a seat can bind to.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TargetKind {
    /// No explicit target (workspace-wide).
    #[default]
    None = 0,
    /// Bind to a window identifier.
    WindowId = 1,
    /// Bind to a process identifier.
    Pid = 2,
    /// Bind to a Chrome DevTools Protocol endpoint.
    CdpEndpoint = 3,
}

impl TargetKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::None),
            1 => Some(Self::WindowId),
            2 => Some(Self::Pid),
            3 => Some(Self::CdpEndpoint),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Lease mode requested for a bound target window.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LeaseMode {
    /// No lease.
    #[default]
    None = 0,
    /// Shared read-only observation.
    SharedReadOnly = 1,
    /// Exclusive access; contests fail if another seat holds it.
    Exclusive = 2,
    /// Exclusive access with preemption of lower-priority seats.
    ExclusivePreempt = 3,
}

impl LeaseMode {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::None),
            1 => Some(Self::SharedReadOnly),
            2 => Some(Self::Exclusive),
            3 => Some(Self::ExclusivePreempt),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Per-seat overlay appearance and capture-isolation settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayConfig {
    /// Whether the overlay is rendered.
    pub visible: bool,
    /// Whether the overlay is hidden from screen capture.
    pub exclude_from_capture: bool,
    /// RGBA color packed as `0xRRGGBBAA`.
    pub rgba_color: u32,
    /// Cursor style identifier.
    pub cursor_style: u8,
    /// Short badge text displayed beside the cursor.
    pub badge_text: String,
    /// Optional cursor theme preset name (e.g. `"dart"`, `"classic-arrow"`, `"modern-arrow"`, `"dark-core"`) or JSON theme specification. Empty string uses the daemon default.
    pub theme_json: String,
}

/// Keymap format carried in `SeatCreated`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeymapFormat {
    /// USB HID Usage Page `0x07` usage codes.
    HidUsagePage07 = 1,
    /// XKB v1 keymap text.
    XkbV1 = 2,
}

impl KeymapFormat {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::HidUsagePage07),
            2 => Some(Self::XkbV1),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}
