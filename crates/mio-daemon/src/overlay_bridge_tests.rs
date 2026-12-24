//! Tests for overlay bridge theme parsing, seat visuals, and cursor transforms.

use mio_overlay::{NullOverlayRenderer, OverlayRenderer};
use mio_proto::{OverlayConfig, Region};
use parking_lot::RwLock;

use super::*;

#[test]
fn empty_theme_spec_inherits_daemon_default() {
    let config = OverlayConfig {
        theme_json: "  ".to_owned(),
        ..OverlayConfig::default()
    };
    assert_eq!(seat_visual_config(&config).theme, None);
}

#[test]
fn preset_theme_spec_resolves_to_theme() {
    let config = OverlayConfig {
        theme_json: "dark-core".to_owned(),
        ..OverlayConfig::default()
    };
    let theme = seat_visual_config(&config).theme.expect("theme parsed");
    assert_eq!(theme.name, "dark-core");
}

#[test]
fn invalid_theme_spec_falls_back_to_default() {
    let config = OverlayConfig {
        theme_json: "{not valid json".to_owned(),
        ..OverlayConfig::default()
    };
    assert_eq!(seat_visual_config(&config).theme, None);
}

#[cfg(windows)]
#[test]
fn cursor_coordinates_transform_from_region_to_physical_pixels() {
    let state = Arc::new(OverlayStateStore::new());
    let renderer: Arc<dyn OverlayRenderer> = Arc::new(NullOverlayRenderer::new());
    let regions = vec![Region {
        region_id: 2,
        x: 1920,
        y: 0,
        width: 1920,
        height: 1080,
        scale_x_fp16: 98_304,
        scale_y_fp16: 98_304,
        refresh_mhz: 60_000,
        flags: 0,
        name: "secondary".to_owned(),
    }];
    let sink = OverlayStoreSink::new(Arc::clone(&state), renderer, Arc::new(RwLock::new(regions)));
    sink.update_cursor(1, 2, 100.0, 50.0, 0);
    let snapshot = state.snapshot();
    let cursor = snapshot.cursors.first().expect("cursor present");
    assert!((cursor.x - 2070.0).abs() < 0.01);
    assert!((cursor.y - 75.0).abs() < 0.01);
}
