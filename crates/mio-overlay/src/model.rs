#![forbid(unsafe_code)]
//! Plain-data visual models shared between input dispatch and the overlay renderer.

use std::time::Instant;

use crate::theme::CursorTheme;

/// A packed RGBA color (`0xRRGGBBAA`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RgbaColor(pub u32);

impl RgbaColor {
    /// Builds a packed color from 8-bit red, green, blue, and alpha channels.
    #[must_use]
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32))
    }

    /// Converts the color into straight (non-premultiplied) `0.0..=1.0` components.
    #[must_use]
    pub fn to_f32_rgba(self) -> (f32, f32, f32, f32) {
        let r = ((self.0 >> 24) & 0xFF) as f32 / 255.0;
        let g = ((self.0 >> 16) & 0xFF) as f32 / 255.0;
        let b = ((self.0 >> 8) & 0xFF) as f32 / 255.0;
        let a = (self.0 & 0xFF) as f32 / 255.0;
        (r, g, b, a)
    }
}

/// Visual cursor shape drawn for a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStyle {
    /// Classic arrow-like cursor.
    Arrow = 0,
    /// Crosshair used for precise targeting.
    Crosshair = 1,
    /// Small pointer dot.
    PointerDot = 2,
    /// Hollow focus ring.
    Ring = 3,
}

/// Per-seat visual configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatVisualConfig {
    /// Whether this seat's cursor and badge should be drawn.
    pub visible: bool,
    /// Whether the overlay window should be excluded from screen capture.
    pub exclude_from_capture: bool,
    /// Primary accent color for the cursor and badge.
    pub color: RgbaColor,
    /// Shape used for the cursor.
    pub cursor_style: CursorStyle,
    /// Optional short badge label (for example, an agent name).
    pub badge_text: String,
    /// Optional per-seat cursor theme override.
    pub theme: Option<CursorTheme>,
}

impl Default for SeatVisualConfig {
    fn default() -> Self {
        Self {
            visible: true,
            exclude_from_capture: true,
            color: RgbaColor::from_rgba(0x2E, 0xA8, 0xFF, 0xFF),
            cursor_style: CursorStyle::Arrow,
            badge_text: String::new(),
            theme: None,
        }
    }
}

/// Full visual state for one seat's overlay cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatCursorState {
    /// Stable seat identifier.
    pub seat_id: u32,
    /// Virtual-desktop X coordinate in physical pixels.
    pub x: f32,
    /// Virtual-desktop Y coordinate in physical pixels.
    pub y: f32,
    /// Bitmask of currently held mouse buttons.
    pub pressed_buttons: u32,
    /// True while the seat has yielded to human input.
    pub yielded: bool,
    /// True while policy blocks actions for this seat.
    pub policy_blocked: bool,
    /// Visual configuration for this seat.
    pub config: SeatVisualConfig,
}

/// Kind of transient annotation overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotationKind {
    /// Bounding-box highlight rectangle.
    HighlightRect = 1,
    /// Expanding pulse centered on a click point.
    PulseClick = 2,
    /// Text label with a colored background.
    Label = 3,
}

/// A transient visual annotation that expires at a deadline.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// Seat that created the annotation.
    pub seat_id: u32,
    /// Annotation shape.
    pub kind: AnnotationKind,
    /// Virtual-desktop X coordinate in physical pixels.
    pub x: f32,
    /// Virtual-desktop Y coordinate in physical pixels.
    pub y: f32,
    /// Width in physical pixels (used by rectangles and labels).
    pub w: f32,
    /// Height in physical pixels (used by rectangles and labels).
    pub h: f32,
    /// Accent color.
    pub color: RgbaColor,
    /// Optional text for [`AnnotationKind::Label`].
    pub text: String,
    /// Instant after which this annotation is considered expired.
    pub expires_at: Instant,
}

/// A fading teleport trail drawn between a cursor's old and new positions.
#[derive(Debug, Clone, PartialEq)]
pub struct TeleportTrail {
    /// Seat that performed the teleport.
    pub seat_id: u32,
    /// Virtual-desktop X coordinate where the jump started.
    pub from_x: f32,
    /// Virtual-desktop Y coordinate where the jump started.
    pub from_y: f32,
    /// Virtual-desktop X coordinate where the jump ended.
    pub to_x: f32,
    /// Virtual-desktop Y coordinate where the jump ended.
    pub to_y: f32,
    /// Accent color copied from the seat config at jump time.
    pub color: RgbaColor,
    /// Instant when the trail animation started.
    pub created_at: Instant,
    /// Instant after which this trail is considered expired.
    pub expires_at: Instant,
}

/// Immutable snapshot rendered by the overlay thread.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySnapshot {
    /// Monotonically increasing snapshot generation.
    pub generation: u64,
    /// Global visibility toggle for all overlay cursors, trails, and annotations.
    pub global_visible: bool,
    /// Whether the overlay window should request capture exclusion.
    pub exclude_from_capture: bool,
    /// Active seat cursors.
    pub cursors: Vec<SeatCursorState>,
    /// Active transient annotations.
    pub annotations: Vec<Annotation>,
    /// Active fading teleport trails.
    pub trails: Vec<TeleportTrail>,
    /// Theme used by seats without a per-seat override.
    pub default_theme: CursorTheme,
}

impl Default for OverlaySnapshot {
    fn default() -> Self {
        Self {
            generation: 0,
            global_visible: true,
            exclude_from_capture: false,
            cursors: Vec::new(),
            annotations: Vec::new(),
            trails: Vec::new(),
            default_theme: CursorTheme::default(),
        }
    }
}
