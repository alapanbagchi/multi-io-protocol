//! Human activity, yield, and policy reason enums.

/// Kind of physical human activity observed.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HumanActivityKind {
    /// Pointer motion or button activity.
    Pointer = 1,
    /// Keyboard activity.
    Keyboard = 2,
}

impl HumanActivityKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Pointer),
            2 => Some(Self::Keyboard),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Reason a seat was yielded to the human user.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YieldReason {
    /// Human preemption due to recent activity.
    HumanPreempt = 1,
    /// Explicit user hotkey.
    UserHotkey = 2,
    /// Lease was revoked by the daemon.
    LeaseRevoked = 3,
}

impl YieldReason {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::HumanPreempt),
            2 => Some(Self::UserHotkey),
            3 => Some(Self::LeaseRevoked),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Reason a target was rejected by the policy guard.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyReason {
    /// Protected process (anti-cheat, DRM, etc.).
    ProtectedProcess = 1,
    /// Elevated/UIPI target.
    ElevatedUipi = 2,
    /// Fullscreen-exclusive application.
    FullscreenExclusive = 3,
    /// Sensitive application (password manager, lock screen).
    SensitiveApp = 4,
    /// Explicit user denylist match.
    UserDenylist = 5,
}

impl PolicyReason {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u16(value: u16) -> Option<Self> {
        match value {
            1 => Some(Self::ProtectedProcess),
            2 => Some(Self::ElevatedUipi),
            3 => Some(Self::FullscreenExclusive),
            4 => Some(Self::SensitiveApp),
            5 => Some(Self::UserDenylist),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }
}

/// Reason a target's resolved delivery tier changed.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TierChangeReason {
    /// A target binding was established.
    TargetBound = 1,
    /// Hover target changed.
    HoverChanged = 2,
    /// A fallback tier became active.
    FallbackActivated = 3,
    /// Policy enforcement changed the tier.
    PolicyEnforced = 4,
}

impl TierChangeReason {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::TargetBound),
            2 => Some(Self::HoverChanged),
            3 => Some(Self::FallbackActivated),
            4 => Some(Self::PolicyEnforced),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}
