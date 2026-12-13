//! Integration tests for cursor themes, serialization, and theme state updates.

use mio_overlay::{
    BadgeStyle, CursorTheme, FillStyle, OverlayStateStore, SeatCursorState, SeatVisualConfig,
    ThemePreset,
};

const PRESETS: [ThemePreset; 4] = [
    ThemePreset::FigmaDart,
    ThemePreset::ClassicOs,
    ThemePreset::FluentWin11,
    ThemePreset::DarkCore,
];

#[test]
fn all_presets_validate_and_roundtrip_through_json() {
    for preset in PRESETS {
        let theme = preset.to_theme();
        theme.validate().unwrap();
        let json = theme.to_json().unwrap();
        let decoded = CursorTheme::from_json(&json).unwrap();
        assert_eq!(theme, decoded, "roundtrip failed for {json}");
    }

    let figma = ThemePreset::FigmaDart.to_theme();
    assert_eq!(CursorTheme::default(), figma);
    assert_eq!(figma.fill, FillStyle::Accent);
    assert_eq!(figma.badge.style, BadgeStyle::SolidAccent);
    assert_eq!(
        figma.points,
        vec![[0.0, 0.0], [17.0, 6.7], [9.8, 8.9], [7.6, 16.1]]
    );

    let dark = ThemePreset::DarkCore.to_theme();
    assert_eq!(dark.fill, FillStyle::DarkCore);
    assert!(dark.outline_use_accent);
    assert_eq!(dark.badge.style, BadgeStyle::DarkPillWithDot);
    assert_eq!(dark.outline_width, 1.8);
}

#[test]
fn parse_spec_handles_preset_names_and_inline_json() {
    assert_eq!(
        CursorTheme::parse_spec("  Figma-Dart ").unwrap(),
        ThemePreset::FigmaDart.to_theme()
    );
    assert_eq!(
        CursorTheme::parse_spec("classic-os").unwrap(),
        ThemePreset::ClassicOs.to_theme()
    );
    assert_eq!(
        CursorTheme::parse_spec("FLUENT-WIN11").unwrap(),
        ThemePreset::FluentWin11.to_theme()
    );
    assert_eq!(
        CursorTheme::parse_spec("dark-core").unwrap(),
        ThemePreset::DarkCore.to_theme()
    );
    assert!(CursorTheme::parse_spec("does-not-exist").is_err());

    let inline = r#"{"name":"mini","points":[[0,0],[10,0],[0,10]]}"#;
    let theme = CursorTheme::parse_spec(inline).unwrap();
    assert_eq!(theme.name, "mini");
    assert_eq!(theme.points.len(), 3);
    assert_eq!(theme.fill, FillStyle::Accent);
    assert_eq!(theme.outline_rgba, 0xFFFF_FFFF);
    assert_eq!(theme.outline_width, 1.6);
    assert_eq!(theme.yielded_alpha, 0.45);
    assert_eq!(theme.blocked_rgba, 0xE63D_3DFF);
    assert_eq!(theme.pressed_ring_radius, 13.0);
    assert!(CursorTheme::parse_spec("{not json").is_err());

    let custom = CursorTheme {
        fill: FillStyle::Custom(0x1122_33FF),
        ..CursorTheme::default()
    };
    let json = custom.to_json().unwrap();
    assert_eq!(CursorTheme::from_json(&json).unwrap(), custom);
}

#[test]
fn invalid_polygons_and_style_bounds_are_rejected() {
    let too_few = CursorTheme {
        points: vec![[0.0, 0.0], [1.0, 1.0]],
        ..CursorTheme::default()
    };
    assert!(too_few.validate().is_err());

    let too_many = CursorTheme {
        points: (0..65).map(|i| [i as f32, 0.0]).collect(),
        ..CursorTheme::default()
    };
    assert!(too_many.validate().is_err());

    let mut nan = CursorTheme::default();
    nan.points[1] = [f32::NAN, 1.0];
    assert!(nan.validate().is_err());

    let mut infinite = CursorTheme::default();
    infinite.points[2][1] = f32::INFINITY;
    assert!(infinite.validate().is_err());

    let mut out_of_range = CursorTheme::default();
    out_of_range.points[0] = [129.0, 0.0];
    assert!(out_of_range.validate().is_err());

    let bad_width = CursorTheme {
        outline_width: 9.0,
        ..CursorTheme::default()
    };
    assert!(bad_width.validate().is_err());

    let bad_alpha = CursorTheme {
        yielded_alpha: 1.5,
        ..CursorTheme::default()
    };
    assert!(bad_alpha.validate().is_err());

    let mut bad_badge = CursorTheme::default();
    bad_badge.badge.height = 4.0;
    assert!(bad_badge.validate().is_err());

    assert!(CursorTheme::from_json(r#"{"name":"x","points":[[0,0]]}"#).is_err());
    assert!(CursorTheme::from_json(r#"{"name":"x","points":[[0,0],[200,0],[0,1]]}"#).is_err());
}

#[test]
fn fingerprint_is_deterministic_and_depends_on_points() {
    let base = CursorTheme::default();
    let same = CursorTheme {
        name: "renamed".to_string(),
        outline_width: 3.0,
        ..base.clone()
    };
    assert_eq!(base.fingerprint(), same.fingerprint());

    let mut moved = base.clone();
    moved.points[1][0] += 0.5;
    assert_ne!(base.fingerprint(), moved.fingerprint());
    assert_eq!(base.fingerprint(), base.clone().fingerprint());
}

fn seat(seat_id: u32) -> SeatCursorState {
    SeatCursorState {
        seat_id,
        x: 10.0,
        y: 20.0,
        pressed_buttons: 0,
        yielded: false,
        policy_blocked: false,
        config: SeatVisualConfig::default(),
    }
}

#[test]
fn state_store_theme_updates_bump_generation_cleanly() {
    let store = OverlayStateStore::new();
    assert_eq!(
        store.snapshot().default_theme,
        CursorTheme::default(),
        "new snapshots must use the default theme"
    );

    let dark = ThemePreset::DarkCore.to_theme();
    store.set_default_theme(dark.clone());
    assert_eq!(store.generation(), 1);
    assert_eq!(store.snapshot().default_theme, dark);

    store.upsert_seat(seat(1));
    let generation = store.generation();
    assert!(store.set_seat_theme(1, Some(dark.clone())));
    assert_eq!(store.generation(), generation + 1);
    assert_eq!(store.snapshot().cursors[0].config.theme, Some(dark.clone()));

    let generation = store.generation();
    assert!(!store.set_seat_theme(999, Some(dark.clone())));
    assert_eq!(
        store.generation(),
        generation,
        "unknown seat must not bump generation"
    );

    assert!(store.set_seat_theme(1, None));
    assert_eq!(store.generation(), generation + 1);
    assert_eq!(store.snapshot().cursors[0].config.theme, None);
}
