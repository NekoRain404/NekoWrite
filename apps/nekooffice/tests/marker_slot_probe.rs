//! NKO-118/129 real Linux filesystem integration probe for the migration
//! intent marker slot adapter. It drives the real `LinuxMarkerSlotPort`
//! through the frozen migration re-exports; no UI and no marker schema
//! decoding happens here.
//!
//! Exclusive fixtures live under the project target directory; no test touches
//! user data or real XDG directories. Deterministic live-file races (growth,
//! truncation, dev/ino replacement, read errors) and unsupported `openat2`
//! are covered by the platform's hook/seam unit tests; real ENOSPC/EIO and
//! `O_TMPFILE`-less filesystems are not constructible here and are recorded as
//! blocked in the slice report rather than faked.

#![cfg(target_os = "linux")]

use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_migration::migration_intent::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerInspectOutcome,
    MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest, MarkerSlotRequestError,
};
use nekooffice_migration::persisted_intent::{
    AttemptId, CommitPort, IntentBinding, IntentPersistenceResult, persist_intent,
};
use nekooffice_platform::LinuxMarkerSlotPort;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = fixture_base();
        fs::create_dir_all(&base).expect("create fixture base");
        let base = fs::canonicalize(&base).expect("canonicalize fixture base");
        for _ in 0..100 {
            let root = base.join(format!(
                "nko118-real-marker-slot-{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("system time")
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture {root:?}: {error}"),
            }
        }
        panic!("could not create exclusive fixture directory");
    }

    fn root(&self) -> &Path {
        &self.root
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn base(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir(&path).expect("create fixture base");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko118-real-marker-slot");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko118-real-marker-slot");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko118-real-marker-slot")
}

fn port() -> LinuxMarkerSlotPort {
    LinuxMarkerSlotPort::new()
}

fn request_for(path: &Path) -> MarkerSlotRequest {
    MarkerSlotRequest::new(path.as_os_str().to_os_string()).expect("valid marker slot base")
}

fn inspect(path: &Path) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    port().inspect(&request_for(path))
}

fn bind(path: &Path) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
    port().bind_commit_port(&request_for(path))
}

fn bind_failure(path: &Path) -> MarkerSlotFailure {
    match bind(path) {
        Err(error) => error,
        Ok(_) => panic!("expected bind failure for {path:?}"),
    }
}

fn present_bytes(outcome: MarkerInspectOutcome) -> Vec<u8> {
    match outcome {
        MarkerInspectOutcome::Present(bytes) => bytes.bytes().to_vec(),
        MarkerInspectOutcome::Absent => panic!("expected present marker bytes, got absent"),
    }
}

fn expect_failure(result: Result<MarkerInspectOutcome, MarkerSlotFailure>) -> MarkerSlotFailure {
    match result {
        Err(error) => error,
        Ok(outcome) => panic!("expected failure, got {outcome:?}"),
    }
}

fn marker_path(base: &Path) -> PathBuf {
    base.join(MIGRATION_MARKER_LEAF)
}

#[derive(Debug, PartialEq, Eq)]
struct SnapshotEntry {
    path: PathBuf,
    file_type: u32,
    mode: u32,
    uid: u32,
    gid: u32,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    link_target: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Snapshot everything except atime: reads may update access time, but must
/// never change modes, ownership, sizes, mtime/ctime, link targets or bytes.
fn snapshot_tree(root: &Path) -> Vec<SnapshotEntry> {
    fn visit(path: &Path, out: &mut Vec<SnapshotEntry>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let file_type = metadata.file_type();
        let bytes = if file_type.is_file() {
            Some(fs::read(path).expect("snapshot bytes"))
        } else {
            None
        };
        let link_target = if file_type.is_symlink() {
            Some(fs::read_link(path).expect("snapshot symlink target"))
        } else {
            None
        };
        out.push(SnapshotEntry {
            path: path.to_path_buf(),
            file_type: metadata.mode() & 0o170000,
            mode: metadata.mode(),
            uid: metadata.uid(),
            gid: metadata.gid(),
            size: metadata.size(),
            mtime: (metadata.mtime(), metadata.mtime_nsec()),
            ctime: (metadata.ctime(), metadata.ctime_nsec()),
            link_target,
            bytes,
        });
        if file_type.is_dir() {
            let mut children = fs::read_dir(path)
                .expect("snapshot read_dir")
                .map(|entry| entry.expect("snapshot entry").path())
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                visit(&child, out);
            }
        }
    }
    let mut out = Vec::new();
    visit(root, &mut out);
    out
}

fn base_names(base: &Path) -> Vec<String> {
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

fn try_mkfifo(path: &Path) -> bool {
    match Command::new("mkfifo").arg(path).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("blocked: mkfifo exited with {status} for fixture");
            false
        }
        Err(error) => {
            eprintln!("blocked: mkfifo tool unavailable: {error}");
            false
        }
    }
}

fn bind_unix_socket(dir: &Path, name: &str) -> Option<UnixListener> {
    if let Ok(handle) = fs::File::open(dir) {
        let via_fd = PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd())).join(name);
        if let Ok(listener) = UnixListener::bind(&via_fd) {
            return Some(listener);
        }
    }
    match UnixListener::bind(dir.join(name)) {
        Ok(listener) => Some(listener),
        Err(error) => {
            eprintln!("blocked: unix socket bind failed for fixture: {error}");
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitClass {
    Persisted,
    ExternalReconciliation,
    Other,
}

fn commit_binding<P: CommitPort + ?Sized>(
    port: &mut P,
    attempt: &str,
    binding: &IntentBinding,
) -> CommitClass {
    match persist_intent(binding.clone(), AttemptId(attempt.to_owned()), port, || {
        false
    }) {
        IntentPersistenceResult::Persisted(_) => CommitClass::Persisted,
        IntentPersistenceResult::ExternalReconciliationRequired { .. } => {
            CommitClass::ExternalReconciliation
        }
        IntentPersistenceResult::NotPublished(_) => CommitClass::Other,
        IntentPersistenceResult::ReconciliationRequired(_) => CommitClass::Other,
    }
}

fn opaque_binding(tag: &[u8]) -> IntentBinding {
    let mut source = b"fixture-source\0\xff".to_vec();
    source.extend_from_slice(tag);
    let mut target = b"fixture-target\0\xfe".to_vec();
    target.extend_from_slice(tag);
    IntentBinding::new(source, target, b"version-v1", tag).expect("valid opaque fixture binding")
}

#[test]
fn real_base_classes_and_empty_slot_are_classified() {
    let fixture = Fixture::new("base-classes");

    let missing = fixture.path("missing").join("nested");
    assert_eq!(
        expect_failure(inspect(&missing)),
        MarkerSlotFailure::BaseMissing
    );
    assert_eq!(bind_failure(&missing), MarkerSlotFailure::BaseMissing);

    let file_base = fixture.path("file-base");
    fs::write(&file_base, b"not a directory").expect("write file base");
    assert_eq!(
        expect_failure(inspect(&file_base)),
        MarkerSlotFailure::BaseNotDirectory
    );
    assert_eq!(
        bind_failure(&file_base),
        MarkerSlotFailure::BaseNotDirectory
    );

    let real = fixture.base("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final symlink");
    assert_eq!(
        expect_failure(inspect(&final_link)),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(bind_failure(&final_link), MarkerSlotFailure::UnsafePath);

    let ancestor_link = fixture.path("ancestor-link");
    symlink(&real, &ancestor_link).expect("ancestor symlink");
    let through_ancestor = ancestor_link.join("sub");
    assert_eq!(
        expect_failure(inspect(&through_ancestor)),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(
        bind_failure(&through_ancestor),
        MarkerSlotFailure::UnsafePath
    );

    let empty = fixture.base("empty");
    assert_eq!(
        inspect(&empty).expect("inspect empty"),
        MarkerInspectOutcome::Absent
    );
    let hold = bind(&empty).expect("bind empty");
    drop(hold);
    assert_eq!(
        inspect(&empty).expect("inspect after bind"),
        MarkerInspectOutcome::Absent
    );
    assert_eq!(base_names(&empty), Vec::<String>::new());

    let denied = fixture.base("denied");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let denied_outcome = inspect(&denied);
    let denied_bind = bind(&denied);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    match (denied_outcome, denied_bind) {
        (Err(MarkerSlotFailure::PermissionDenied), Err(MarkerSlotFailure::PermissionDenied)) => {}
        (Ok(_), Ok(_)) => {
            eprintln!("blocked: euid 0 bypasses directory permission checks");
        }
        (inspect_result, bind_result) => panic!(
            "unexpected permission classification: inspect={inspect_result:?} bind_err={:?}",
            bind_result.err()
        ),
    }
    assert!(!marker_path(&denied).exists());
}

#[test]
fn inspect_regular_boundaries_special_leaves_and_sentinel_snapshot() {
    let fixture = Fixture::new("inspect");
    let base = fixture.base("base");
    fs::write(fixture.path("outside.bin"), b"outside\0\xff").expect("write outside");
    fs::write(fixture.path("before.bin"), b"before").expect("write before");
    fs::write(fixture.path("after.bin"), b"after").expect("write after");

    assert_eq!(
        inspect(&base).expect("inspect absent"),
        MarkerInspectOutcome::Absent
    );

    fs::write(marker_path(&base), b"").expect("write empty marker");
    assert_eq!(
        present_bytes(inspect(&base).expect("inspect empty")),
        Vec::<u8>::new(),
        "empty marker is present zero bytes, never absent"
    );
    fs::write(marker_path(&base), [0x01u8]).expect("write one byte");
    assert_eq!(
        present_bytes(inspect(&base).expect("inspect one")),
        vec![0x01]
    );

    let literal = b"literal\0\xff\x7fopaque marker bytes".to_vec();
    fs::write(marker_path(&base), literal.as_slice()).expect("write opaque marker");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        present_bytes(inspect(&base).expect("inspect opaque")),
        literal
    );
    assert_eq!(snapshot_tree(fixture.root()), before);

    let max = vec![0x5Au8; MIGRATION_MARKER_MAX_FILE_BYTES];
    fs::write(marker_path(&base), max.as_slice()).expect("write MAX");
    assert_eq!(present_bytes(inspect(&base).expect("inspect MAX")), max);
    let overlong = vec![0xA5u8; MIGRATION_MARKER_MAX_FILE_BYTES + 1];
    fs::write(marker_path(&base), overlong.as_slice()).expect("write MAX+1");
    assert_eq!(expect_failure(inspect(&base)), MarkerSlotFailure::Oversized);
    fs::remove_file(marker_path(&base)).expect("remove overlong marker");

    fs::write(fixture.path("symlink-target"), b"target").expect("write symlink target");
    symlink(fixture.path("symlink-target"), marker_path(&base)).expect("symlink marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::UnsafePath
    );
    fs::remove_file(marker_path(&base)).expect("remove symlink");
    symlink(fixture.path("dangling-target"), marker_path(&base)).expect("dangling marker symlink");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::UnsafePath
    );
    fs::remove_file(marker_path(&base)).expect("remove dangling");

    fs::create_dir(marker_path(&base)).expect("directory marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::NotRegular
    );
    fs::remove_dir(marker_path(&base)).expect("remove directory");

    if try_mkfifo(&marker_path(&base)) {
        assert_eq!(
            expect_failure(inspect(&base)),
            MarkerSlotFailure::NotRegular
        );
        fs::remove_file(marker_path(&base)).expect("remove FIFO");
    }
    if let Some(_listener) = bind_unix_socket(&base, MIGRATION_MARKER_LEAF) {
        assert_eq!(
            expect_failure(inspect(&base)),
            MarkerSlotFailure::NotRegular
        );
        fs::remove_file(marker_path(&base)).expect("remove socket");
    }

    fs::write(marker_path(&base), b"unreadable").expect("write marker");
    fs::set_permissions(marker_path(&base), fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let unreadable = inspect(&base);
    fs::set_permissions(marker_path(&base), fs::Permissions::from_mode(0o600)).expect("restore");
    match unreadable {
        Err(MarkerSlotFailure::PermissionDenied) => {}
        Ok(_) => eprintln!("blocked: euid 0 bypasses leaf permission checks"),
        Err(other) => panic!("unexpected unreadable leaf failure: {other:?}"),
    }
}

#[test]
fn bind_commit_create_only_writes_exact_bytes_and_inspect_round_trips() {
    let fixture = Fixture::new("commit");
    let base = fixture.base("base");
    let sentinels = fixture.base("sentinels");
    fs::write(sentinels.join("before.bin"), b"before sentinel").expect("write sentinel");
    fs::write(sentinels.join("after.bin"), b"after sentinel").expect("write sentinel");
    let sentinel_before = snapshot_tree(&sentinels);
    let binding = opaque_binding(b"create");
    let expected = binding.encode();
    assert!(expected.contains(&0u8) && expected.contains(&0xFFu8));

    let mut commit_port = bind(&base).expect("bind commit port");
    assert_eq!(
        commit_binding(commit_port.as_mut(), "probe-create", &binding),
        CommitClass::Persisted
    );
    assert_eq!(
        fs::read(marker_path(&base)).expect("committed marker bytes"),
        expected,
        "bound commit port must write exact candidate bytes"
    );
    assert_eq!(
        present_bytes(inspect(&base).expect("post-commit inspect")),
        expected,
        "post-commit inspect must read the same exact bytes back"
    );
    assert_eq!(base_names(&base), vec![MIGRATION_MARKER_LEAF.to_owned()]);
    assert_eq!(snapshot_tree(&sentinels), sentinel_before);

    let mut existing = bind(&base).expect("bind existing slot");
    let before = snapshot_tree(&base);
    assert_eq!(
        commit_binding(
            existing.as_mut(),
            "probe-existing",
            &opaque_binding(b"other")
        ),
        CommitClass::ExternalReconciliation
    );
    assert_eq!(fs::read(marker_path(&base)).expect("unchanged"), expected);
    assert_eq!(
        snapshot_tree(&base),
        before,
        "existing marker must not change"
    );
}

#[test]
fn existing_literal_marker_is_never_overwritten_and_inspect_returns_it() {
    let fixture = Fixture::new("existing-literal");
    let base = fixture.base("base");
    let literal = b"pre-existing\0\xff marker, not our schema".to_vec();
    fs::write(marker_path(&base), literal.as_slice()).expect("write existing marker");
    let before = snapshot_tree(fixture.root());
    let mut commit_port = bind(&base).expect("bind slot");
    assert_eq!(
        commit_binding(
            commit_port.as_mut(),
            "probe-conflict",
            &opaque_binding(b"new")
        ),
        CommitClass::ExternalReconciliation
    );
    assert_eq!(
        fs::read(marker_path(&base)).expect("existing bytes"),
        literal
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(
        present_bytes(inspect(&base).expect("inspect existing")),
        literal
    );
    assert_eq!(base_names(&base), vec![MIGRATION_MARKER_LEAF.to_owned()]);
}

#[test]
fn two_concurrent_bound_ports_publish_only_one_marker() {
    for race in 0..4 {
        let fixture = Fixture::new(&format!("race-{race}"));
        let base = fixture.base("base");
        let first_binding = opaque_binding(format!("race-{race}-first").as_bytes());
        let second_binding = opaque_binding(format!("race-{race}-second").as_bytes());
        let first_port = bind(&base).expect("bind first port");
        let second_port = bind(&base).expect("bind second port");
        let barrier = Arc::new(Barrier::new(2));
        let classes = thread::scope(|scope| {
            let first_barrier = Arc::clone(&barrier);
            let first_binding_ref = &first_binding;
            let first = scope.spawn(move || {
                let mut port = first_port;
                first_barrier.wait();
                commit_binding(port.as_mut(), &format!("race-{race}-a"), first_binding_ref)
            });
            let second_barrier = Arc::clone(&barrier);
            let second_binding_ref = &second_binding;
            let second = scope.spawn(move || {
                let mut port = second_port;
                second_barrier.wait();
                commit_binding(port.as_mut(), &format!("race-{race}-b"), second_binding_ref)
            });
            [
                first.join().expect("first worker"),
                second.join().expect("second worker"),
            ]
        });
        let persisted = classes
            .iter()
            .filter(|class| **class == CommitClass::Persisted)
            .count();
        let existing = classes
            .iter()
            .filter(|class| **class == CommitClass::ExternalReconciliation)
            .count();
        assert_eq!((persisted, existing), (1, 1), "race {race}: {classes:?}");
        let stored = present_bytes(inspect(&base).expect("inspect winner"));
        let first_bytes = first_binding.encode();
        let second_bytes = second_binding.encode();
        assert!(
            stored == first_bytes || stored == second_bytes,
            "stored bytes must equal the single winner candidate"
        );
        assert_eq!(base_names(&base), vec![MIGRATION_MARKER_LEAF.to_owned()]);
    }
}

#[test]
fn symlink_ancestor_is_rejected_before_any_creation() {
    let fixture = Fixture::new("symlink");
    let real = fixture.base("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let ancestor = fixture.path("ancestor");
    symlink(&real, &ancestor).expect("ancestor symlink");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        bind_failure(&ancestor.join("sub")),
        MarkerSlotFailure::UnsafePath
    );
    assert!(bind(&ancestor.join("sub")).is_err());
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert!(!real.join("sub").join(MIGRATION_MARKER_LEAF).exists());
}

#[test]
fn path_policy_and_failures_do_not_echo_raw_paths_or_os_strings() {
    let raw_cases: Vec<(std::ffi::OsString, MarkerSlotRequestError)> = vec![
        (std::ffi::OsString::from(""), MarkerSlotRequestError::Empty),
        (
            std::ffi::OsString::from("relative/path"),
            MarkerSlotRequestError::Relative,
        ),
        (
            std::ffi::OsString::from("/tmp/trailing/"),
            MarkerSlotRequestError::EmptySegment,
        ),
        (
            std::ffi::OsString::from("/tmp//double"),
            MarkerSlotRequestError::EmptySegment,
        ),
        (
            std::ffi::OsString::from("/tmp/./dot"),
            MarkerSlotRequestError::CurrentDirectory,
        ),
        (
            std::ffi::OsString::from("/tmp/../dotdot"),
            MarkerSlotRequestError::ParentDirectory,
        ),
        (
            std::ffi::OsString::from_vec(b"/tmp/nul\0byte".to_vec()),
            MarkerSlotRequestError::NulByte,
        ),
    ];
    for (raw, expected) in raw_cases {
        let shown = String::from_utf8_lossy(raw.as_os_str().as_bytes()).into_owned();
        let error = MarkerSlotRequest::new(raw).expect_err("invalid base must be rejected");
        assert_eq!(error, expected);
        let rendered = format!("{error} {error:?}");
        if !shown.is_empty() {
            assert!(!rendered.contains(&shown), "{rendered}");
        }
        assert!(!rendered.to_lowercase().contains("os error"), "{rendered}");
    }
    assert!(MarkerSlotRequest::new("/").is_ok(), "root base is allowed");

    let fixture = Fixture::new("no-leak");
    let missing = fixture.path("secret-raw-path-\u{00e9}");
    let failure = expect_failure(inspect(&missing));
    assert_eq!(failure, MarkerSlotFailure::BaseMissing);
    let rendered = format!("{failure} {failure:?}");
    assert_eq!(rendered, "BaseMissing BaseMissing");
    assert!(!rendered.contains("secret-raw-path"));

    let base = fixture.base("base");
    fs::write(marker_path(&base), b"bytes\0\xff").expect("write marker");
    let outcome = inspect(&base).expect("inspect");
    let debug = format!("{outcome:?}");
    assert_eq!(debug, "Present(MarkerFileBytes(len=7))");
    assert!(!debug.contains("secret-raw-path"));
}
