#![forbid(unsafe_code)]
//! Extensible, data-driven cursor themes with JSON and preset support.

mod presets;
mod validate;

pub use presets::ThemePreset;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::OverlayError;

/// How the cursor polygon interior is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FillStyle {
    /// Use the seat's accent color.
    #[default]
    Accent,
    /// Use the dark core color (`#18181BFF`).
    DarkCore,
    /// Use an explicit packed RGBA color.
    Custom(u32),
}

/// Style of the label badge drawn beside a cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum BadgeStyle {
    /// Solid accent-colored pill with white text.
    #[default]
    SolidAccent,
    /// Dark pill with accent border, status dot, and white text.
    DarkPillWithDot,
}

/// Offset and opacity of the soft cursor drop shadow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowSpec {
    /// Horizontal shadow offset in logical pixels.
    pub dx: f32,
    /// Vertical shadow offset in logical pixels.
    pub dy: f32,
    /// Shadow opacity in `0.0..=1.0`.
    pub opacity: f32,
}

impl Default for ShadowSpec {
    fn default() -> Self {
        Self {
            dx: 1.0,
            dy: 2.0,
            opacity: 0.35,
        }
    }
}

/// Geometry, placement, and styling of the cursor label badge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BadgeSpec {
    /// Visual style of the badge pill.
    pub style: BadgeStyle,
    /// Horizontal offset from the cursor hotspot in logical pixels.
    pub offset_x: f32,
    /// Vertical offset from the cursor hotspot in logical pixels.
    pub offset_y: f32,
    /// Badge height in logical pixels.
    pub height: f32,
    /// Pill corner radius in logical pixels.
    pub corner_radius: f32,
    /// Outline border width in logical pixels.
    pub border_width: f32,
    /// Badge background opacity in `0.0..=1.0`.
    pub opacity: f32,
}

impl Default for BadgeSpec {
    fn default() -> Self {
        Self {
            style: BadgeStyle::SolidAccent,
            offset_x: 16.0,
            offset_y: 17.0,
            height: 19.0,
            corner_radius: 9.5,
            border_width: 1.2,
            opacity: 0.92,
        }
    }
}

fn default_outline_rgba() -> u32 {
    0xFFFF_FFFF
}
fn default_outline_width() -> f32 {
    1.6
}
fn default_yielded_alpha() -> f32 {
    0.45
}
fn default_blocked_rgba() -> u32 {
    0xE63D_3DFF
}
fn default_pressed_ring_radius() -> f32 {
    13.0
}
fn default_theme_name() -> String {
    "custom".to_string()
}

/// Complete visual specification for drawing a themed cursor and badge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorTheme {
    /// Human-readable theme name.
    #[serde(default = "default_theme_name")]
    pub name: String,
    /// Polygon vertices in logical px relative to hotspot `(0.0, 0.0)`.
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
    /// Interior fill style.
    #[serde(default)]
    pub fill: FillStyle,
    /// Packed outline RGBA; `0` disables the outline.
    #[serde(default = "default_outline_rgba")]
    pub outline_rgba: u32,
    /// Use the seat accent color for the outline of dark-core cursors.
    #[serde(default)]
    pub outline_use_accent: bool,
    /// Outline stroke width in logical pixels.
    #[serde(default = "default_outline_width")]
    pub outline_width: f32,
    /// Drop shadow specification.
    #[serde(default)]
    pub shadow: ShadowSpec,
    /// Badge specification.
    #[serde(default)]
    pub badge: BadgeSpec,
    /// Alpha multiplier while the seat is yielded.
    #[serde(default = "default_yielded_alpha")]
    pub yielded_alpha: f32,
    /// Packed fill RGBA when policy blocks the seat.
    #[serde(default = "default_blocked_rgba")]
    pub blocked_rgba: u32,
    /// Pressed-button ring radius in logical pixels.
    #[serde(default = "default_pressed_ring_radius")]
    pub pressed_ring_radius: f32,
}

impl Default for CursorTheme {
    fn default() -> Self {
        ThemePreset::FigmaDart.to_theme()
    }
}

impl CursorTheme {
    /// Parses and validates a theme from JSON text.
    pub fn from_json(json: &str) -> Result<Self, OverlayError> {
        let theme: Self = serde_json::from_str(json)
            .map_err(|error| OverlayError::Theme(format!("invalid theme JSON: {error}")))?;
        theme.validate()?;
        Ok(theme)
    }

    /// Serializes the theme to compact JSON.
    pub fn to_json(&self) -> Result<String, OverlayError> {
        serde_json::to_string(self)
            .map_err(|error| OverlayError::Theme(format!("failed to encode theme JSON: {error}")))
    }

    /// Loads and validates a theme from a JSON file.
    pub fn from_file(path: &Path) -> Result<Self, OverlayError> {
        let json = std::fs::read_to_string(path).map_err(|error| {
            OverlayError::Theme(format!(
                "failed to read theme file {}: {error}",
                path.display()
            ))
        })?;
        Self::from_json(&json)
    }

    /// Parses inline JSON (starting with `{`) or a named built-in preset.
    pub fn parse_spec(spec: &str) -> Result<Self, OverlayError> {
        let trimmed = spec.trim();
        if trimmed.starts_with('{') {
            return Self::from_json(trimmed);
        }
        let preset = ThemePreset::from_name(trimmed)
            .ok_or_else(|| OverlayError::Theme(format!("unknown cursor theme '{trimmed}'")))?;
        let theme = preset.to_theme();
        theme.validate()?;
        Ok(theme)
    }

    /// Deterministic FNV-1a hash of the polygon point bytes for cache lookup.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let mut hash = OFFSET;
        for point in &self.points {
            for value in point {
                for byte in value.to_bits().to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(PRIME);
                }
            }
        }
        hash
    }
}
