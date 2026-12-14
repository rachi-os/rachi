//! The revision counter of a plugin place (05.3).

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rachi_plugin::revision::{self, PLACE_UNKNOWN, PlaceBatch, PlaceState};
use tempfile::TempDir;

fn known(state: PlaceState) -> u64 {
    match state {
        PlaceState::Known(found) => found.revision,
        other => panic!("not a known place: {other:?}"),
    }
}

#[test]
fn two_parallel_installs_do_not_lose_an_increment() {
    let root = TempDir::new().unwrap();
    let file = root.path().join("plugins/revision.json");
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let file = file.clone();
            thread::spawn(move || {
                for _ in 0..10 {
                    revision::bump(&file).unwrap();
                }
            })
        })
        .collect();
    for handle in threads {
        handle.join().unwrap();
    }
    assert_eq!(known(revision::read(&file)), 80);
}

#[test]
fn reader_never_sees_half_a_file() {
    let root = TempDir::new().unwrap();
    let file = root.path().join("revision.json");
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..300 {
                revision::bump(&file).unwrap();
            }
            done.store(true, Ordering::SeqCst);
        });
        let mut last = 0;
        while !done.load(Ordering::SeqCst) {
            match revision::read(&file) {
                PlaceState::Absent => {}
                PlaceState::Known(found) => {
                    assert!(found.revision >= last);
                    last = found.revision;
                }
                PlaceState::Unknown(reason) => panic!("half a file: {reason:?}"),
            }
        }
    });
    assert_eq!(known(revision::read(&file)), 300);
}

#[test]
fn corrupt_revision_marks_place_unknown() {
    let root = TempDir::new().unwrap();
    let file = root.path().join("revision.json");
    fs::write(&file, "{ \"schemaVersion\": 1, \"rev").unwrap();
    let PlaceState::Unknown(unknown) = revision::read(&file) else {
        panic!("a corrupt file must be unknown");
    };
    assert_eq!(unknown.finding_id(), PLACE_UNKNOWN);

    fs::write(
        &file,
        r#"{"schemaVersion": 99, "revision": 5, "writtenAt": 0}"#,
    )
    .unwrap();
    assert!(matches!(revision::read(&file), PlaceState::Unknown(_)));
    assert!(
        revision::bump(&file).is_err(),
        "a newer file is never overwritten"
    );

    fs::write(&file, "garbage").unwrap();
    assert_eq!(revision::bump(&file).unwrap().revision, 1);
    assert_eq!(known(revision::read(&file)), 1);
}

#[test]
fn placement_series_is_one_revision() {
    let root = TempDir::new().unwrap();
    let file = root.path().join("revision.json");
    let window = Duration::from_millis(500);
    let start = Instant::now();
    let mut batch = PlaceBatch::new(window);
    assert_eq!(PlaceBatch::default().window(), revision::DEFAULT_WINDOW);
    for step in 0..10 {
        batch.record(start + Duration::from_millis(step * 40));
        assert!(
            batch
                .flush_due(&file, start + Duration::from_millis(step * 40))
                .unwrap()
                .is_none()
        );
    }
    assert!(matches!(revision::read(&file), PlaceState::Absent));
    let flushed = batch
        .flush_due(&file, start + Duration::from_millis(360 + 500))
        .unwrap();
    assert_eq!(flushed.unwrap().revision, 1);
    assert!(
        batch
            .flush_due(&file, start + Duration::from_secs(9))
            .unwrap()
            .is_none()
    );
    assert_eq!(known(revision::read(&file)), 1);
}
