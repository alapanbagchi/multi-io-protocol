//! Integration tests for overlay state snapshots and headless rendering.

use std::sync::Arc;
use std::time::{Duration, Instant};

use mio_overlay::{
    Annotation, AnnotationKind, CursorStyle, NullOverlayRenderer, OverlayRenderer,
    OverlayStateStore, RgbaColor, SeatCursorState, SeatVisualConfig,
};

fn seat(seat_id: u32) -> SeatCursorState {
    SeatCursorState {
        seat_id,
        x: 10.0,
        y: 20.0,
        pressed_buttons: 0,
        yielded: false,
        policy_blocked: false,
        config: SeatVisualConfig {
            badge_text: format!("seat-{seat_id}"),
            ..SeatVisualConfig::default()
        },
    }
}

fn annotation(expires_at: Instant) -> Annotation {
    annotation_for(1, expires_at)
}

fn annotation_for(seat_id: u32, expires_at: Instant) -> Annotation {
    Annotation {
        seat_id,
        kind: AnnotationKind::HighlightRect,
        x: 0.0,
        y: 0.0,
        w: 100.0,
        h: 50.0,
        color: RgbaColor::from_rgba(255, 128, 0, 255),
        text: "focus".to_string(),
        expires_at,
    }
}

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
fn annotations_expire_according_to_ttl_and_clear_works() {
    let store = OverlayStateStore::new();
    let now = Instant::now();
    store.add_annotation(annotation(now + Duration::from_secs(5)));
    store.add_annotation(annotation(now + Duration::from_secs(60)));
    assert_eq!(store.snapshot().annotations.len(), 2);

    let removed = store.prune_expired(now + Duration::from_secs(10));
    assert_eq!(removed, 1);
    assert_eq!(store.snapshot().annotations.len(), 1);
    assert!(store.snapshot().annotations[0].expires_at > now + Duration::from_secs(10));

    assert_eq!(store.prune_expired(now + Duration::from_secs(10)), 0);
    let generation = store.generation();
    assert_eq!(store.prune_expired(now + Duration::from_secs(10)), 0);
    assert_eq!(store.generation(), generation);
    assert_eq!(store.clear_annotations(), 1);
    assert!(store.snapshot().annotations.is_empty());
    assert_eq!(store.clear_annotations(), 0);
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
fn remove_seat_also_removes_its_annotations() {
    let store = OverlayStateStore::new();
    let expires = Instant::now() + Duration::from_secs(30);
    store.upsert_seat(seat(1));
    store.upsert_seat(seat(2));
    store.add_annotation(annotation_for(1, expires));
    store.add_annotation(annotation_for(1, expires));
    store.add_annotation(annotation_for(2, expires));
    store.add_annotation(annotation_for(3, expires));

    assert!(store.remove_seat(1));
    let snapshot = store.snapshot();
    assert_eq!(snapshot.cursors.len(), 1);
    assert_eq!(snapshot.cursors[0].seat_id, 2);
    assert_eq!(snapshot.annotations.len(), 2);
    assert!(snapshot.annotations.iter().all(|a| a.seat_id != 1));
    assert!(store.snapshot().annotations.iter().any(|a| a.seat_id == 2));
    assert!(store.snapshot().annotations.iter().any(|a| a.seat_id == 3));
}

#[test]
fn remove_seat_removes_annotations_even_without_a_cursor() {
    let store = OverlayStateStore::new();
    store.add_annotation(annotation_for(7, Instant::now() + Duration::from_secs(30)));
    assert!(store.remove_seat(7));
    assert!(store.snapshot().annotations.is_empty());
    assert!(!store.remove_seat(7));
}

#[test]
fn clear_seat_annotations_only_clears_target_seat() {
    let store = OverlayStateStore::new();
    let expires = Instant::now() + Duration::from_secs(30);
    store.add_annotation(annotation_for(1, expires));
    store.add_annotation(annotation_for(2, expires));
    store.add_annotation(annotation_for(1, expires));

    let generation = store.generation();
    assert_eq!(store.clear_seat_annotations(1), 2);
    assert!(store.generation() > generation);
    let snapshot = store.snapshot();
    assert_eq!(snapshot.annotations.len(), 1);
    assert_eq!(snapshot.annotations[0].seat_id, 2);

    let generation = store.generation();
    assert_eq!(store.clear_seat_annotations(1), 0);
    assert_eq!(store.generation(), generation);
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
fn null_overlay_renderer_tracks_lifecycle_and_redraws() {
    let mut renderer: Box<dyn OverlayRenderer> = Box::new(NullOverlayRenderer::new());
    assert!(!renderer.is_capture_excluded());
    renderer.start().unwrap();
    renderer.request_redraw();
    renderer.request_redraw();
    assert!(!renderer.is_capture_excluded());
    renderer.shutdown();

    let typed = NullOverlayRenderer::new();
    assert!(!typed.is_started());
    assert_eq!(typed.redraw_requests(), 0);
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
