//! Input enum types shared by atomic input operations.

/// Mouse button identifier (wire `u16`).
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// Primary (left) button.
    Left = 1,
    /// Secondary (right) button.
    Right = 2,
    /// Middle/wheel button.
    Middle = 3,
    /// Extra button 1.
    X1 = 4,
    /// Extra button 2.
    X2 = 5,
}

impl MouseButton {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u16(value: u16) -> Option<Self> {
        match value {
            1 => Some(Self::Left),
            2 => Some(Self::Right),
            3 => Some(Self::Middle),
            4 => Some(Self::X1),
            5 => Some(Self::X2),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }
}

/// State of a key (or, restricted to `Up`/`Down`, a button).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyState {
    /// Key/button released.
    Up = 0,
    /// Key/button pressed.
    Down = 1,
    /// Key held and repeating (keyboard only).
    Repeat = 2,
}

impl KeyState {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Up),
            1 => Some(Self::Down),
            2 => Some(Self::Repeat),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Lifecycle phase of a synthetic touch contact.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TouchPhase {
    /// Contact begins.
    Down = 0,
    /// Contact moves while held.
    Move = 1,
    /// Contact ends normally.
    Up = 2,
    /// Contact cancelled (e.g. preemption).
    Cancel = 3,
}

impl TouchPhase {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Down),
            1 => Some(Self::Move),
            2 => Some(Self::Up),
            3 => Some(Self::Cancel),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Unit of a scroll delta.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollUnit {
    /// Discrete wheel lines.
    Lines = 0,
    /// Continuous pixel deltas.
    Pixels = 1,
}

impl ScrollUnit {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Lines),
            1 => Some(Self::Pixels),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// How committed text should be applied.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextCommitMode {
    /// Append/type text as keyboard-like input.
    Append = 0,
    /// Replace the current value of the focused field.
    ReplaceValue = 1,
}

impl TextCommitMode {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Append),
            1 => Some(Self::ReplaceValue),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Semantic accessibility/bridge action kind.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SemanticActionKind {
    /// Invoke the default action of an element.
    Invoke = 1,
    /// Move focus to an element.
    Focus = 2,
    /// Scroll an element into view.
    ScrollIntoView = 3,
    /// Toggle an element.
    Toggle = 4,
    /// Select an element.
    Select = 5,
}

impl SemanticActionKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Invoke),
            2 => Some(Self::Focus),
            3 => Some(Self::ScrollIntoView),
            4 => Some(Self::Toggle),
            5 => Some(Self::Select),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Kind of non-interactive overlay annotation cue.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnotationKind {
    /// Clear existing annotations.
    Clear = 0,
    /// Highlight a rectangle.
    HighlightRect = 1,
    /// Pulse a click indicator.
    PulseClick = 2,
    /// Draw a text label.
    Label = 3,
}

impl AnnotationKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Clear),
            1 => Some(Self::HighlightRect),
            2 => Some(Self::PulseClick),
            3 => Some(Self::Label),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}
