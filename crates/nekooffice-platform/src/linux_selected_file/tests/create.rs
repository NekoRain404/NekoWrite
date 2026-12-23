use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;

use nekooffice_storage::selected_file::{CancelFlag, MAX_SELECTED_FILE_BYTES};

use super::*;

#[test]
fn creates_empty_and_opaque_bytes_exactly_without_touching_sentinels() {
    let fixture = Fixture::new("create-exact");
    let base = fixture.dir("base");
    let sentinels = fixture.dir("sentinels");
    fs::write(sentinels.join("before.bin"), b"before\0\xff").expect("write sentinel");
    fs::write(sentinels.join("after.bin"), b"after\0\xfe").expect("write sentinel");
    let sentinel_before = snapshot_tree(&sentinels);

    let empty = base.join("empty.md");
    assert_eq!(write(&empty, Vec::new(), 1), Outcome::Created);
    assert_eq!(fs::read(&empty).expect("read empty copy"), Vec::<u8>::new());
    assert_eq!(
        fs::metadata(&empty).expect("metadata").len(),
        0,
        "empty copy must exist as a zero-byte regular file"
    );

    let opaque = base.join("opaque.MDX");
    let bytes = b"\0opaque copy bytes\xff\x7f\r\n".to_vec();
    assert_eq!(write(&opaque, bytes.clone(), 2), Outcome::Created);
    assert_eq!(fs::read(&opaque).expect("read opaque copy"), bytes);
    assert_eq!(base_names(&base), vec!["empty.md", "opaque.MDX"]);
    assert_eq!(snapshot_tree(&sentinels), sentinel_before);
}

#[test]
fn creates_a_max_sized_copy_exactly() {
    let fixture = Fixture::new("create-max");
    let base = fixture.dir("base");
    let path = base.join("max.md");
    let bytes = vec![0x5Au8; MAX_SELECTED_FILE_BYTES];
    assert_eq!(write(&path, bytes.clone(), 9), Outcome::Created);
    let stored = fs::read(&path).expect("read max copy");
    assert_eq!(stored.len(), MAX_SELECTED_FILE_BYTES);
    assert_eq!(stored, bytes);
    assert_eq!(base_names(&base), vec!["max.md"]);
}

#[test]
fn cancelled_copy_creates_no_file_and_preserves_snapshot() {
    let fixture = Fixture::new("cancel");
    let base = fixture.dir("base");
    let path = base.join("cancelled.md");
    fs::write(base.join("sentinel.bin"), b"sentinel").expect("write sentinel");
    let before = snapshot_tree(fixture.root());
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        write_with_cancel(&path, b"never written".to_vec(), 5, &cancel),
        Outcome::Cancelled
    );
    assert!(!path.exists());
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn two_concurrent_writers_publish_only_one_copy() {
    for race in 0..4 {
        let fixture = Fixture::new(&format!("race-{race}"));
        let base = fixture.dir("base");
        let path = base.join("race.md");
        let first_bytes = format!("race-{race}-first").into_bytes();
        let second_bytes = format!("race-{race}-second").into_bytes();
        let first_request = request_for(&path, first_bytes.clone(), race * 2 + 1);
        let second_request = request_for(&path, second_bytes.clone(), race * 2 + 2);
        let barrier = Arc::new(Barrier::new(2));
        let outcomes = thread::scope(|scope| {
            let first_barrier = Arc::clone(&barrier);
            let first = scope.spawn(move || {
                first_barrier.wait();
                port().write_new_file(&first_request, &CancelFlag::new())
            });
            let second_barrier = Arc::clone(&barrier);
            let second = scope.spawn(move || {
                second_barrier.wait();
                port().write_new_file(&second_request, &CancelFlag::new())
            });
            [
                first.join().expect("first writer"),
                second.join().expect("second writer"),
            ]
        });
        let created = outcomes
            .iter()
            .filter(|outcome| **outcome == Outcome::Created)
            .count();
        let exists = outcomes
            .iter()
            .filter(|outcome| **outcome == Outcome::TargetExists)
            .count();
        assert_eq!(
            (created, exists),
            (1, 1),
            "race {race} must create exactly one copy: {outcomes:?}"
        );
        let stored = fs::read(&path).expect("read winning copy");
        assert!(stored == first_bytes || stored == second_bytes);
        assert_eq!(base_names(&base), vec!["race.md"]);
    }
}
