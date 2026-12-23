//! NKO-118 persisted-intent boundary through the real Linux create-only port.
//!
//! Every file is an exclusive project-target fixture. The opaque binding is
//! not a path policy or the existing migration marker's content protocol.

#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use nekooffice_migration::persisted_intent::{
    AttemptId, IntentBinding, IntentPersistenceResult, ReconcileCause, ReconcileStep,
    ReconcileVerdict, RefusalReason, persist_intent,
};
use nekooffice_platform::LinuxFileCommitPort;

const INTENT_NAME: &str = "fixture-intent.bin";
const SENTINEL_NAME: &str = "existing-user.bin";
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    target: PathBuf,
    marker: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../desktop/src-tauri/target");
        let target = fs::canonicalize(target).expect("existing project Cargo target");
        let base = target.join("nko118-intent-probe");
        fs::create_dir_all(&base).expect("create fixture-only parent");
        for _ in 0..100 {
            let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = base.join(format!("{label}-{}-{serial}", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    let source = root.join("source");
                    let target = root.join("target");
                    let marker = root.join("nekooffice.migration");
                    fs::create_dir(&source).expect("create fixture source");
                    fs::create_dir(&target).expect("create fixture target");
                    fs::write(source.join(SENTINEL_NAME), b"source sentinel\0\xFF")
                        .expect("write source sentinel");
                    fs::write(target.join(SENTINEL_NAME), b"target sentinel\0\xFE")
                        .expect("write target sentinel");
                    fs::write(&marker, b"opaque marker, never a journal\0\xFD")
                        .expect("write fixture marker");
                    fs::set_permissions(
                        source.join(SENTINEL_NAME),
                        fs::Permissions::from_mode(0o640),
                    )
                    .expect("set fixture source permissions");
                    return Self {
                        root,
                        source,
                        target,
                        marker,
                    };
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create exclusive fixture {root:?}: {error}"),
            }
        }
        panic!("could not create exclusive fixture directory");
    }

    fn slot(&self) -> PathBuf {
        self.target.join(INTENT_NAME)
    }

    fn port(&self) -> LinuxFileCommitPort {
        let directory = File::open(&self.target).expect("open authorized fixture handle");
        LinuxFileCommitPort::from_directory(directory, INTENT_NAME)
            .expect("bind real Linux port to fixture slot")
    }

    fn protected_snapshot(&self) -> BTreeMap<PathBuf, SnapshotEntry> {
        let mut entries = snapshot(&self.source);
        entries.extend(snapshot(&self.marker));
        entries.extend(snapshot(&self.target.join(SENTINEL_NAME)));
        entries
    }

    fn assert_target_entries(&self, has_intent: bool) {
        let mut names: Vec<OsString> = fs::read_dir(&self.target)
            .expect("read fixture target entries")
            .map(|entry| entry.expect("fixture directory entry").file_name())
            .collect();
        names.sort();
        let mut expected = vec![OsString::from(SENTINEL_NAME)];
        if has_intent {
            expected.push(OsString::from(INTENT_NAME));
        }
        expected.sort();
        assert_eq!(names, expected, "no named staging file may remain");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only this create_dir-owned fixture is removed; shared target and
        // historical evidence are never cleanup candidates.
        if let Err(error) = fs::remove_dir_all(&self.root) {
            if thread::panicking() {
                eprintln!("fixture cleanup failed for {:?}: {error}", self.root);
            } else {
                panic!("fixture cleanup failed for {:?}: {error}", self.root);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EntryMetadata {
    dev: u64,
    inode: u64,
    mode: u32,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

#[derive(Debug, PartialEq, Eq)]
enum EntryContent {
    Directory(Vec<OsString>),
    File(Vec<u8>),
    Symlink(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
struct SnapshotEntry {
    metadata: EntryMetadata,
    content: EntryContent,
}

fn snapshot(path: &Path) -> BTreeMap<PathBuf, SnapshotEntry> {
    fn visit(path: &Path, entries: &mut BTreeMap<PathBuf, SnapshotEntry>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot fixture metadata");
        let file_type = metadata.file_type();
        let metadata = EntryMetadata {
            dev: metadata.dev(),
            inode: metadata.ino(),
            mode: metadata.mode(),
            size: metadata.size(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        };
        let content = if file_type.is_symlink() {
            EntryContent::Symlink(fs::read_link(path).expect("snapshot fixture symlink"))
        } else if file_type.is_dir() {
            let mut children: Vec<PathBuf> = fs::read_dir(path)
                .expect("snapshot fixture directory")
                .map(|entry| entry.expect("snapshot directory entry").path())
                .collect();
            children.sort();
            let names = children
                .iter()
                .map(|child| child.file_name().expect("fixture child name").to_owned())
                .collect();
            for child in children {
                visit(&child, entries);
            }
            EntryContent::Directory(names)
        } else {
            assert!(
                file_type.is_file(),
                "fixture contains only ordinary entries"
            );
            EntryContent::File(fs::read(path).expect("snapshot fixture bytes"))
        };
        entries.insert(path.to_owned(), SnapshotEntry { metadata, content });
    }

    let mut entries = BTreeMap::new();
    visit(path, &mut entries);
    entries
}

fn binding() -> IntentBinding {
    IntentBinding::new(b"fixture-source", b"fixture-target", b"v1", b"confirmed")
        .expect("valid fixture binding")
}

fn id(value: &str) -> AttemptId {
    AttemptId(value.to_owned())
}

#[test]
fn complete_linux_commit_returns_bound_receipt_and_only_creates_private_intent() {
    let fixture = Fixture::new("complete");
    let before = fixture.protected_snapshot();
    let binding = binding();
    let attempt = id("complete");
    let mut port = fixture.port();
    let mut visible_at_boundary = Vec::new();
    let result = persist_intent(binding.clone(), attempt.clone(), &mut port, || {
        visible_at_boundary.push(fixture.slot().exists());
        false
    });
    let IntentPersistenceResult::Persisted(receipt) = result else {
        panic!("full real commit did not produce a receipt: {result:?}");
    };
    assert_eq!(receipt.binding(), &binding);
    assert_eq!(receipt.attempt_id(), &attempt);
    assert_eq!(receipt.fingerprint().0.len(), 64);
    assert!(
        receipt
            .fingerprint()
            .0
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    );
    let bytes = fs::read(fixture.slot()).expect("read committed fixture intent");
    assert_eq!(bytes, binding.encode());
    assert_eq!(IntentBinding::decode(&bytes), Ok(binding));
    // The first three command boundaries precede publication. Visibility
    // alone is not a receipt: sync and read-back must still complete.
    assert_eq!(visible_at_boundary, [false, false, false, true, true]);
    fixture.assert_target_entries(true);
    assert_eq!(fixture.protected_snapshot(), before);
}

#[test]
fn existing_same_or_different_binding_needs_external_reconciliation_without_overwrite() {
    let fixture = Fixture::new("existing");
    let first = binding();
    let mut port = fixture.port();
    assert!(matches!(
        persist_intent(first.clone(), id("first"), &mut port, || false),
        IntentPersistenceResult::Persisted(_)
    ));
    let before = snapshot(&fixture.root);
    let different = IntentBinding::new(b"different-source", b"target", b"v2", b"different-confirm")
        .expect("valid different binding");
    for (index, binding) in [first, different].into_iter().enumerate() {
        let attempt = id(&format!("existing-{index}"));
        let result = persist_intent(binding, attempt.clone(), &mut fixture.port(), || false);
        match result {
            IntentPersistenceResult::ExternalReconciliationRequired { attempt_id } => {
                assert_eq!(attempt_id, attempt);
            }
            other => panic!("existing slot must not grant another receipt: {other:?}"),
        }
        assert_eq!(snapshot(&fixture.root), before);
        fixture.assert_target_entries(true);
    }
}

#[test]
fn simultaneous_real_adapters_same_slot_produce_exactly_one_receipt() {
    for race in 0..4 {
        let fixture = Fixture::new(&format!("race-{race}"));
        let before = fixture.protected_snapshot();
        let directory = File::open(&fixture.target).expect("open shared authorized handle");
        let mut ports = [
            LinuxFileCommitPort::from_directory(
                directory.try_clone().expect("clone handle"),
                INTENT_NAME,
            )
            .expect("bind first real adapter"),
            LinuxFileCommitPort::from_directory(directory, INTENT_NAME)
                .expect("bind second real adapter"),
        ];
        let start = Arc::new(Barrier::new(2));
        let results = thread::scope(|scope| {
            let handles: Vec<_> = ports
                .iter_mut()
                .enumerate()
                .map(|(index, port)| {
                    let start = Arc::clone(&start);
                    scope.spawn(move || {
                        let binding = IntentBinding::new(
                            b"fixture-source",
                            b"fixture-target",
                            b"v1",
                            format!("racer-{index}"),
                        )
                        .expect("valid racing binding");
                        start.wait();
                        persist_intent(binding, id(&format!("race-{race}-{index}")), port, || false)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("racing worker"))
                .collect::<Vec<_>>()
        });
        let bytes = fs::read(fixture.slot()).expect("one winner published the slot");
        let stored = IntentBinding::decode(&bytes).expect("valid winner record");
        let mut persisted = 0;
        let mut external = 0;
        for result in results {
            match result {
                IntentPersistenceResult::Persisted(receipt) => {
                    persisted += 1;
                    assert_eq!(receipt.binding(), &stored);
                }
                IntentPersistenceResult::ExternalReconciliationRequired { .. } => external += 1,
                other => panic!("same-slot race returned an unexpected outcome: {other:?}"),
            }
        }
        assert_eq!((persisted, external), (1, 1));
        fixture.assert_target_entries(true);
        assert_eq!(fixture.protected_snapshot(), before);
    }
}

#[test]
fn opaque_non_utf8_and_nul_binding_round_trips_through_disk_without_path_interpretation() {
    let fixture = Fixture::new("raw-binding");
    let before = fixture.protected_snapshot();
    let binding = IntentBinding::new(
        b"../source\xFF\0",
        b"/not-a-real-target/\xFE",
        b"v\0\xFD",
        b"yes\n\xFC",
    )
    .expect("fields are opaque bytes, not OS paths");
    let result = persist_intent(
        binding.clone(),
        id("raw-binding"),
        &mut fixture.port(),
        || false,
    );
    let IntentPersistenceResult::Persisted(receipt) = result else {
        panic!("raw binding did not persist: {result:?}");
    };
    let stored = fs::read(fixture.slot()).expect("read raw fixture record");
    let decoded = IntentBinding::decode(&stored).expect("decode raw fixture record");
    assert_eq!(decoded.source(), b"../source\xFF\0");
    assert_eq!(decoded.target(), b"/not-a-real-target/\xFE");
    assert_eq!(decoded.version(), b"v\0\xFD");
    assert_eq!(decoded.confirmation(), b"yes\n\xFC");
    assert_eq!(receipt.binding(), &decoded);
    assert_eq!(decoded, binding);
    fixture.assert_target_entries(true);
    assert_eq!(fixture.protected_snapshot(), before);
}

#[test]
fn cancellation_before_each_pre_publish_command_leaves_no_intent_or_named_temp() {
    for cancel_at in 1..=3 {
        let fixture = Fixture::new(&format!("cancel-{cancel_at}"));
        let before = fixture.protected_snapshot();
        let mut polls = 0;
        let result = persist_intent(binding(), id("cancel"), &mut fixture.port(), || {
            polls += 1;
            polls == cancel_at
        });
        assert!(matches!(
            result,
            IntentPersistenceResult::NotPublished(RefusalReason::Cancelled)
        ));
        assert_eq!(polls, cancel_at);
        assert!(
            matches!(fs::symlink_metadata(fixture.slot()), Err(error) if error.kind() == io::ErrorKind::NotFound)
        );
        fixture.assert_target_entries(false);
        assert_eq!(fixture.protected_snapshot(), before);
    }
}

#[test]
fn cancellation_after_publish_keeps_read_only_reconciliation_even_when_candidate_matches() {
    let fixture = Fixture::new("cancel-published");
    let before = fixture.protected_snapshot();
    let binding = binding();
    let attempt = id("cancel-published");
    let mut port = fixture.port();
    let mut polls = 0;
    let result = persist_intent(binding.clone(), attempt.clone(), &mut port, || {
        polls += 1;
        polls == 4
    });
    let IntentPersistenceResult::ReconciliationRequired(mut reconciliation) = result else {
        panic!("post-publish cancellation must not report success: {result:?}");
    };
    assert_eq!(polls, 4);
    assert_eq!(reconciliation.binding(), &binding);
    assert_eq!(reconciliation.ticket().attempt(), &attempt);
    assert_eq!(
        reconciliation.ticket().cause(),
        ReconcileCause::CancelledAfterPublish
    );
    assert_eq!(reconciliation.ticket().verdict(), None);
    assert_eq!(
        fs::read(fixture.slot()).expect("published candidate"),
        binding.encode()
    );
    let published = snapshot(&fixture.target);
    assert_eq!(
        reconciliation.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(
        reconciliation.ticket().verdict(),
        Some(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(
        reconciliation.reconcile_once(&mut port),
        ReconcileStep::Ignored
    );
    assert_eq!(snapshot(&fixture.target), published);
    fixture.assert_target_entries(true);
    assert_eq!(fixture.protected_snapshot(), before);
}

#[test]
fn existing_slot_symlink_is_never_followed_or_replaced() {
    for target in ["../source/existing-user.bin", "../missing-target"] {
        let fixture = Fixture::new("symlink");
        symlink(target, fixture.slot()).expect("create pre-existing fixture symlink");
        let before = snapshot(&fixture.root);
        let result = persist_intent(binding(), id("symlink"), &mut fixture.port(), || false);
        assert!(matches!(
            result,
            IntentPersistenceResult::NotPublished(RefusalReason::TargetUnreadable)
        ));
        assert!(
            fs::symlink_metadata(fixture.slot())
                .expect("slot still exists")
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_link(fixture.slot()).expect("unchanged symlink"),
            Path::new(target)
        );
        assert_eq!(snapshot(&fixture.root), before);
        fixture.assert_target_entries(true);
    }
}
