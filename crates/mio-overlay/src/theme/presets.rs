#![forbid(unsafe_code)]
//! Built-in cursor theme presets.

use super::{BadgeSpec, BadgeStyle, CursorTheme, FillStyle, ShadowSpec};

/// Named built-in cursor appearance presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    /// Sleek angular dart (default).
    FigmaDart,
    /// Classic operating-system arrow.
    ClassicOs,
    /// Rounded Fluent Windows 11 arrow.
    FluentWin11,
    /// Dark-core classic arrow with seat-accent outline.
    DarkCore,
}

impl ThemePreset {
    /// Resolves a preset by its kebab-case name, case-insensitively.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        if name.eq_ignore_ascii_case("figma-dart") {
            Some(Self::FigmaDart)
        } else if name.eq_ignore_ascii_case("classic-os") {
            Some(Self::ClassicOs)
        } else if name.eq_ignore_ascii_case("fluent-win11") {
            Some(Self::FluentWin11)
        } else if name.eq_ignore_ascii_case("dark-core") {
            Some(Self::DarkCore)
        } else {
            None
        }
    }

    /// Builds the full theme definition for this preset.
    #[must_use]
    pub fn to_theme(self) -> CursorTheme {
        match self {
            Self::FigmaDart => CursorTheme {
                name: "figma-dart".to_string(),
                points: vec![[0.0, 0.0], [17.0, 6.7], [9.8, 8.9], [7.6, 16.1]],
                fill: FillStyle::Accent,
                outline_rgba: 0xFFFF_FFFF,
                outline_use_accent: false,
                outline_width: 1.6,
                shadow: ShadowSpec::default(),
                badge: BadgeSpec {
                    offset_x: 14.0,
                    offset_y: 15.0,
                    corner_radius: 9.5,
                    ..BadgeSpec::default()
                },
                ..CursorTheme::preset_base()
            },
            Self::ClassicOs => CursorTheme {
                name: "classic-os".to_string(),
                points: vec![
                    [0.0, 0.0],
                    [0.0, 19.5],
                    [4.8, 14.9],
                    [8.2, 21.6],
                    [11.1, 20.1],
                    [7.7, 13.5],
                    [14.2, 13.5],
                ],
                fill: FillStyle::Accent,
                outline_width: 1.5,
                badge: BadgeSpec {
                    offset_x: 16.0,
                    offset_y: 17.0,
                    corner_radius: 6.0,
                    ..BadgeSpec::default()
                },
                ..CursorTheme::preset_base()
            },
            Self::FluentWin11 => CursorTheme {
                name: "fluent-win11".to_string(),
                points: vec![
                    [0.0, 0.0],
                    [15.5, 11.2],
                    [8.4, 11.2],
                    [7.1, 12.1],
                    [2.4, 18.0],
                    [0.0, 17.4],
                ],
                fill: FillStyle::Accent,
                outline_width: 1.5,
                badge: BadgeSpec {
                    offset_x: 15.0,
                    offset_y: 15.0,
                    corner_radius: 6.0,
                    ..BadgeSpec::default()
                },
                ..CursorTheme::preset_base()
            },
            Self::DarkCore => CursorTheme {
                name: "dark-core".to_string(),
                points: vec![
                    [0.0, 0.0],
                    [0.0, 19.5],
                    [4.8, 14.9],
                    [8.2, 21.6],
                    [11.1, 20.1],
                    [7.7, 13.5],
                    [14.2, 13.5],
                ],
                fill: FillStyle::DarkCore,
                outline_use_accent: true,
                outline_width: 1.8,
                badge: BadgeSpec {
                    style: BadgeStyle::DarkPillWithDot,
                    offset_x: 16.0,
                    offset_y: 17.0,
                    corner_radius: 9.5,
                    ..BadgeSpec::default()
                },
                ..CursorTheme::preset_base()
            },
        }
    }
}

impl CursorTheme {
    /// Shared defaults used while assembling preset literals.
    fn preset_base() -> Self {
        Self {
            name: String::new(),
            points: Vec::new(),
            fill: FillStyle::Accent,
            outline_rgba: 0xFFFF_FFFF,
            outline_use_accent: false,
            outline_width: 1.6,
            shadow: ShadowSpec::default(),
            badge: BadgeSpec::default(),
            yielded_alpha: 0.45,
            blocked_rgba: 0xE63D_3DFF,
            pressed_ring_radius: 13.0,
        }
    }
}
