//! Integration tests for annotation expiry, clearing, and seat cleanup.

use std::time::{Duration, Instant};

mod common;

use common::{annotation_for, seat};
use mio_overlay::OverlayStateStore;

#[test]
fn annotations_expire_according_to_ttl_and_clear_works() {
    let store = OverlayStateStore::new();
    let now = Instant::now();
    store.add_annotation(annotation_for(1, now + Duration::from_secs(5)));
    store.add_annotation(annotation_for(1, now + Duration::from_secs(60)));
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
