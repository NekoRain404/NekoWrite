use std::fs;
use std::os::unix::fs::symlink;
use std::sync::{Arc, Barrier};
use std::thread;

use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerSlotFailure,
};
use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitOutcome, CommitPort, CommitRequest,
    RefusalReason,
};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Terminal {
    Committed,
    AlreadyExists,
    NotPublishedOther,
    Reconcile,
}

fn commit_bytes<P: CommitPort + ?Sized>(
    port: &mut P,
    attempt_id: &str,
    bytes: Vec<u8>,
) -> Terminal {
    let request = CommitRequest {
        attempt: AttemptId(attempt_id.to_owned()),
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(bytes),
    };
    let attempt = CommitAttempt::execute(request, port, || false);
    match attempt.outcome().expect("terminal commit outcome") {
        CommitOutcome::Committed(_) => Terminal::Committed,
        CommitOutcome::NotPublished(RefusalReason::AlreadyExists) => Terminal::AlreadyExists,
        CommitOutcome::NotPublished(_) => Terminal::NotPublishedOther,
        CommitOutcome::Reconcile(_) => Terminal::Reconcile,
    }
}

fn base_names(base: &std::path::Path) -> Vec<String> {
    let mut names = fs::read_dir(base)
        .expect("read fixture base")
        .map(|entry| {
            entry
                .expect("fixture entry")
                .file_name()
                .to_str()
                .expect("ascii fixture name")
                .to_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn bind_and_commit_write_opaque_bytes_exactly_and_inspect_reads_them_back() {
    let fixture = Fixture::new("commit-exact");
    let base = fixture.base("base");
    fs::write(base.join("sentinel.bin"), b"sentinel\0\xFE").expect("write sentinel");
    let before = snapshot_tree(fixture.root());
    let candidate = b"opaque marker bytes\0\xFF\x01platform-never-decodes".to_vec();
    let mut port = port()
        .bind_commit_port(&request_for(&base))
        .expect("bind commit port");
    assert_eq!(
        commit_bytes(port.as_mut(), "exact-1", candidate.clone()),
        Terminal::Committed
    );
    assert_eq!(
        fs::read(base.join(MIGRATION_MARKER_LEAF)).expect("marker bytes"),
        candidate
    );
    assert_eq!(
        base_names(&base),
        vec!["nekooffice.migration", "sentinel.bin"]
    );
    assert_eq!(
        present_bytes(expect_outcome(inspect(&base))),
        candidate,
        "post-commit inspect reads the same exact bytes"
    );
    // The commit itself must preserve the unrelated sentinel exactly; atime is
    // deliberately excluded from the snapshot.
    let after = snapshot_tree(fixture.root());
    let sentinel_before = before
        .iter()
        .find(|entry| entry.path.ends_with("sentinel.bin"))
        .expect("sentinel snapshot");
    let sentinel_after = after
        .iter()
        .find(|entry| entry.path.ends_with("sentinel.bin"))
        .expect("sentinel snapshot");
    assert_eq!(sentinel_after, sentinel_before);
}

#[test]
fn empty_and_max_sized_opaque_bytes_round_trip_through_commit() {
    for (label, candidate) in [
        ("empty", Vec::<u8>::new()),
        ("max", vec![0x3Cu8; MIGRATION_MARKER_MAX_FILE_BYTES]),
    ] {
        let fixture = Fixture::new(&format!("commit-{label}"));
        let base = fixture.base("base");
        let mut port = port()
            .bind_commit_port(&request_for(&base))
            .expect("bind commit port");
        assert_eq!(
            commit_bytes(port.as_mut(), label, candidate.clone()),
            Terminal::Committed
        );
        assert_eq!(present_bytes(expect_outcome(inspect(&base))), candidate);
    }
}

#[test]
fn existing_marker_is_never_overwritten() {
    let fixture = Fixture::new("existing");
    let base = fixture.base("base");
    let existing = b"existing marker must survive".to_vec();
    fs::write(base.join(MIGRATION_MARKER_LEAF), &existing).expect("write existing marker");
    let before = snapshot_tree(fixture.root());
    let mut port = port()
        .bind_commit_port(&request_for(&base))
        .expect("bind commit port");
    assert_eq!(
        commit_bytes(port.as_mut(), "existing-1", b"replacement".to_vec()),
        Terminal::AlreadyExists
    );
    assert_eq!(
        fs::read(base.join(MIGRATION_MARKER_LEAF)).expect("existing bytes"),
        existing
    );
    assert_eq!(base_names(&base), vec!["nekooffice.migration"]);
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(present_bytes(expect_outcome(inspect(&base))), existing);
}

#[test]
fn two_concurrent_binds_publish_exactly_one_marker_without_named_temp_residue() {
    for race in 0..4 {
        let fixture = Fixture::new(&format!("race-{race}"));
        let base = fixture.base("base");
        let first = b"candidate-one".to_vec();
        let second = b"candidate-two".to_vec();
        let first_port = port()
            .bind_commit_port(&request_for(&base))
            .expect("bind first port");
        let second_port = port()
            .bind_commit_port(&request_for(&base))
            .expect("bind second port");
        let barrier = Arc::new(Barrier::new(2));
        let results = thread::scope(|scope| {
            let first_barrier = Arc::clone(&barrier);
            let first_handle = scope.spawn(move || {
                let mut port = first_port;
                first_barrier.wait();
                commit_bytes(port.as_mut(), &format!("race-{race}-one"), first.clone())
            });
            let second_barrier = Arc::clone(&barrier);
            let second_handle = scope.spawn(move || {
                let mut port = second_port;
                second_barrier.wait();
                commit_bytes(port.as_mut(), &format!("race-{race}-two"), second.clone())
            });
            [first_handle.join(), second_handle.join()]
        });
        let terminals = [
            *results[0].as_ref().expect("first worker"),
            *results[1].as_ref().expect("second worker"),
        ];
        let committed = terminals
            .iter()
            .filter(|terminal| **terminal == Terminal::Committed)
            .count();
        let exists = terminals
            .iter()
            .filter(|terminal| **terminal == Terminal::AlreadyExists)
            .count();
        assert_eq!(
            (committed, exists),
            (1, 1),
            "race {race} must publish exactly one marker: {terminals:?}"
        );
        let stored = present_bytes(expect_outcome(inspect(&base)));
        assert!(
            stored == b"candidate-one".to_vec() || stored == b"candidate-two".to_vec(),
            "stored bytes must equal one winner"
        );
        assert_eq!(base_names(&base), vec!["nekooffice.migration"]);
    }
}

#[test]
fn symlink_ancestor_and_bad_base_never_bind_or_create() {
    let fixture = Fixture::new("symlink-bind");
    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create subdir");
    let ancestor = fixture.path("ancestor");
    symlink(&real, &ancestor).expect("ancestor symlink");
    let file_base = fixture.path("plain-file");
    fs::write(&file_base, b"file").expect("write file base");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        bind_failure(&ancestor.join("sub")),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(
        bind_failure(&fixture.path("missing")),
        MarkerSlotFailure::BaseMissing
    );
    assert_eq!(
        bind_failure(&file_base),
        MarkerSlotFailure::BaseNotDirectory
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert!(!real.join("sub").join(MIGRATION_MARKER_LEAF).exists());
}
