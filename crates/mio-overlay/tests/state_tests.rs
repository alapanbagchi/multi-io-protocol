//! Integration tests for overlay state snapshots and headless rendering.

use std::sync::Arc;
use std::time::{Duration, Instant};

mod common;

use common::{annotation, seat};
use mio_overlay::{CursorStyle, OverlayStateStore, RgbaColor};

#[test]
fn snapshot_generation_increments_on_mutations_and_old_arcs_stay_immutable() {
    let store = OverlayStateStore::new();
    assert_eq!(store.generation(), 0);
    let initial = store.snapshot();
    assert_eq!(initial.generation, 0);

    store.upsert_seat(seat(1));
    assert_eq!(store.generation(), 1);
    assert_eq!(
        initial.generation, 0,
        "old Arc snapshots must stay immutable"
    );

    assert!(store.update_cursor_pos(1, 42.0, 84.0));
    assert_eq!(store.generation(), 2);
    let snapshot = store.snapshot();
    assert_eq!(snapshot.generation, 2);
    assert_eq!(snapshot.cursors[0].x, 42.0);
    assert_eq!(snapshot.cursors[0].y, 84.0);

    assert!(store.update_seat_flags(1, true, false));
    assert_eq!(store.generation(), 3);
    assert!(store.snapshot().cursors[0].yielded);

    assert!(!store.update_cursor_pos(999, 1.0, 1.0));
    assert_eq!(
        store.generation(),
        3,
        "unknown seat must not bump generation"
    );
}

#[test]
fn upsert_updates_existing_seat_and_remove_seat_works() {
    let store = OverlayStateStore::new();
    store.upsert_seat(seat(1));
    store.upsert_seat(seat(2));

    let mut moved = seat(1);
    moved.x = 500.0;
    moved.config.cursor_style = CursorStyle::Ring;
    store.upsert_seat(moved);

    let snapshot = store.snapshot();
    assert_eq!(snapshot.cursors.len(), 2);
    let first = snapshot.cursors.iter().find(|c| c.seat_id == 1).unwrap();
    assert_eq!(first.x, 500.0);
    assert_eq!(first.config.cursor_style, CursorStyle::Ring);

    assert!(store.remove_seat(1));
    assert!(!store.remove_seat(1));
    let snapshot = store.snapshot();
    assert_eq!(snapshot.cursors.len(), 1);
    assert_eq!(snapshot.cursors[0].seat_id, 2);
}

#[test]
fn capture_exclusion_flag_propagates_from_seats_and_override() {
    let store = OverlayStateStore::new();
    assert!(!store.snapshot().exclude_from_capture);

    let mut hidden = seat(1);
    hidden.config.exclude_from_capture = true;
    store.upsert_seat(hidden);
    assert!(store.snapshot().exclude_from_capture);

    let mut visible = seat(1);
    visible.config.exclude_from_capture = false;
    store.upsert_seat(visible);
    assert!(!store.snapshot().exclude_from_capture);

    store.set_capture_exclusion(true);
    assert!(store.snapshot().exclude_from_capture);
    store.set_capture_exclusion(false);
    assert!(!store.snapshot().exclude_from_capture);

    let mut hidden = seat(2);
    hidden.config.exclude_from_capture = true;
    store.upsert_seat(hidden);
    assert!(store.snapshot().exclude_from_capture);
    store.remove_seat(2);
    assert!(!store.snapshot().exclude_from_capture);
}

#[test]
fn update_cursor_state_updates_position_buttons_and_generation() {
    let store = OverlayStateStore::new();
    store.upsert_seat(seat(1));
    let generation = store.generation();

    assert!(store.update_cursor_state(1, 123.5, 456.25, 0b101));
    assert!(store.generation() > generation);
    let snapshot = store.snapshot();
    let cursor = &snapshot.cursors[0];
    assert_eq!(cursor.x, 123.5);
    assert_eq!(cursor.y, 456.25);
    assert_eq!(cursor.pressed_buttons, 0b101);

    let generation = store.generation();
    assert!(!store.update_cursor_state(999, 1.0, 2.0, 1));
    assert_eq!(store.generation(), generation);
}

#[test]
fn clear_all_empties_cursors_and_annotations() {
    let store = OverlayStateStore::new();
    store.upsert_seat(seat(1));
    store.add_annotation(annotation(Instant::now() + Duration::from_secs(30)));
    store.clear_all();
    let snapshot = store.snapshot();
    assert!(snapshot.cursors.is_empty());
    assert!(snapshot.annotations.is_empty());
}

#[test]
fn store_is_send_and_sync_and_shared_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<OverlayStateStore>();
    assert_send_sync::<Arc<OverlayStateStore>>();

    let store = Arc::new(OverlayStateStore::new());
    let producer = Arc::clone(&store);
    let handle = std::thread::spawn(move || {
        producer.upsert_seat(seat(7));
        producer.update_cursor_pos(7, 1.0, 2.0);
    });
    handle.join().unwrap();
    let snapshot = store.snapshot();
    assert_eq!(snapshot.cursors.len(), 1);
    assert_eq!(snapshot.cursors[0].x, 1.0);
}

#[test]
fn teleport_threshold_jump_records_colored_trail() {
    let store = OverlayStateStore::new();
    let color = RgbaColor::from_rgba(0x12, 0x34, 0x56, 0xFF);
    let mut first = seat(1);
    first.x = 100.0;
    first.y = 200.0;
    first.config.color = color;
    store.upsert_seat(first);

    assert!(store.update_cursor_pos(1, 148.0, 200.0));
    let snapshot = store.snapshot();
    assert_eq!(snapshot.trails.len(), 1);
    let trail = &snapshot.trails[0];
    assert_eq!(trail.seat_id, 1);
    assert_eq!((trail.from_x, trail.from_y), (100.0, 200.0));
    assert_eq!((trail.to_x, trail.to_y), (148.0, 200.0));
    assert_eq!(trail.color, color);
    assert_eq!(
        trail.expires_at - trail.created_at,
        Duration::from_millis(250)
    );
    assert!(store.has_active_animations());
}

#[test]
fn teleport_detection_also_applies_to_cursor_state_updates() {
    let store = OverlayStateStore::new();
    let mut first = seat(2);
    first.x = 30.0;
    first.y = 40.0;
    store.upsert_seat(first);

    assert!(store.update_cursor_state(2, 30.0, 140.0, 1));
    let trail = &store.snapshot().trails[0];
    assert_eq!((trail.from_x, trail.from_y), (30.0, 40.0));
    assert_eq!((trail.to_x, trail.to_y), (30.0, 140.0));
}

#[test]
fn small_move_does_not_record_trail() {
    let store = OverlayStateStore::new();
    let mut initial = seat(1);
    initial.x = 100.0;
    initial.y = 100.0;
    store.upsert_seat(initial);

    assert!(store.update_cursor_pos(1, 147.9, 100.0));
    assert!(store.snapshot().trails.is_empty());
    assert!(!store.has_active_animations());
}

#[test]
fn prune_expired_removes_trails_and_clears_active_animations() {
    let store = OverlayStateStore::new();
    let mut initial = seat(1);
    initial.x = 10.0;
    initial.y = 10.0;
    store.upsert_seat(initial);
    assert!(store.update_cursor_pos(1, 110.0, 10.0));
    let trail = store.snapshot().trails[0].clone();
    assert!(store.has_active_animations());

    assert_eq!(store.prune_expired(trail.created_at), 0);
    assert_eq!(store.snapshot().trails.len(), 1);
    assert_eq!(store.prune_expired(trail.expires_at), 1);
    assert!(store.snapshot().trails.is_empty());
    assert!(!store.has_active_animations());
}

#[test]
fn remove_seat_removes_only_its_trails() {
    let store = OverlayStateStore::new();
    for id in [1, 2] {
        let mut initial = seat(id);
        initial.x = 10.0;
        initial.y = 10.0;
        store.upsert_seat(initial);
        assert!(store.update_cursor_pos(id, 200.0, 10.0));
    }
    assert_eq!(store.snapshot().trails.len(), 2);

    assert!(store.remove_seat(1));
    let snapshot = store.snapshot();
    assert_eq!(snapshot.trails.len(), 1);
    assert!(snapshot.trails.iter().all(|t| t.seat_id == 2));
    assert!(store.has_active_animations());
}

#[test]
fn global_visibility_toggle_updates_snapshot_and_generation() {
    let store = OverlayStateStore::new();
    assert!(store.is_global_visible());
    assert!(store.snapshot().global_visible);

    let gen0 = store.generation();
    store.set_global_visible(true);
    assert_eq!(
        store.generation(),
        gen0,
        "no-op toggle must not bump generation"
    );

    store.set_global_visible(false);
    assert!(!store.is_global_visible());
    assert!(!store.snapshot().global_visible);
    assert_eq!(store.generation(), gen0 + 1);

    store.set_global_visible(true);
    assert!(store.is_global_visible());
    assert!(store.snapshot().global_visible);
    assert_eq!(store.generation(), gen0 + 2);
}
