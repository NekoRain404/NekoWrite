//! NKO-129/118 real Linux filesystem integration probe for the fresh empty
//! root provider. It drives the real `LinuxFreshRootPort` with raw protocol
//! requests; no UI, no record schema parsing.
//!
//! Real ENOSPC/EIO and kernels without openat2 are not safely constructible
//! here and are covered only by the platform's pure errno mapping tests; this
//! probe never fakes an OS failure.

#![cfg(target_os = "linux")]

use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_migration::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootEntries, FreshRootEntry, FreshRootGuardState,
    FreshRootObserveOutcome, FreshRootPort, FreshRootRecordObservation, FreshRootRefusal,
    FreshRootRequest, ROOT_RECORD_LEAF,
};
use nekooffice_platform::LinuxFreshRootPort;

const TARGET: &str = "nekooffice";
const GUARD_LEGACY: &str = "dev.nekowite.app";
const GUARD_MARKER: &str = "nekooffice.migration";
// Arbitrary fixed bytes: the platform adapter must copy them verbatim without
// interpreting the record schema.
const FIXED_RECORD: &[u8] = b"NKOROOT\x00probe-fixed-record\x00\xff\x7f";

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
                "nko129-real-fresh-root-{label}-{}-{}-{}",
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

    fn base(&self) -> PathBuf {
        let base = self.root.join("base");
        fs::create_dir(&base).expect("create base directory");
        base
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko129-real-fresh-root");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko129-real-fresh-root");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko129-real-fresh-root")
}

fn request_for(base: &Path, record: &[u8]) -> FreshRootRequest {
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        TARGET,
        GUARD_LEGACY,
        GUARD_MARKER,
        record.to_vec(),
    )
    .expect("valid probe request")
}

fn record_path(base: &Path) -> PathBuf {
    base.join(TARGET).join(ROOT_RECORD_LEAF)
}

fn target_path(base: &Path) -> PathBuf {
    base.join(TARGET)
}

fn entry_names(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn snapshot_tree(root: &Path) -> Vec<(PathBuf, u32, i64, i64, Vec<u8>)> {
    fn visit(path: &Path, out: &mut Vec<(PathBuf, u32, i64, i64, Vec<u8>)>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let bytes = if metadata.file_type().is_file() {
            fs::read(path).expect("read file bytes")
        } else {
            Vec::new()
        };
        out.push((
            path.to_path_buf(),
            metadata.mode(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            bytes,
        ));
        if metadata.file_type().is_dir() {
            let mut children = fs::read_dir(path)
                .expect("read dir")
                .map(|entry| entry.expect("entry").path())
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

#[test]
fn real_provider_confirms_create_and_observes_without_upgrade() {
    let fixture = Fixture::new("confirm");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let port = LinuxFreshRootPort::new();
    let created = match port.create(&request, &CancelFlag::new()) {
        FreshRootCreateOutcome::CreatedConfirmed(observation) => observation,
        other => panic!("expected CreatedConfirmed, got {other:?}"),
    };
    assert_eq!(
        created.entries(),
        &FreshRootEntries::One(FreshRootEntry::new(ROOT_RECORD_LEAF).expect("leaf"))
    );
    let FreshRootRecordObservation::Present(file) = created.record() else {
        panic!("created record must be present");
    };
    assert!(file.regular());
    assert_eq!(file.bytes(), FIXED_RECORD);
    assert_eq!(created.guards(), [FreshRootGuardState::Absent; 2]);
    assert!(created.base_sync_confirmed());
    assert!(created.commit_confirmed());
    assert!(created.directory().is_directory());
    assert!(created.directory().owner_matches_euid());
    assert!(created.directory().path_matches_fd());
    assert!(created.directory().mode() & 0o077 == 0);
    assert_eq!(
        fs::read(record_path(&base)).expect("on-disk record"),
        FIXED_RECORD,
        "read-back bytes must equal request.record_bytes()"
    );
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);

    let observed = match port.observe(&request) {
        FreshRootObserveOutcome::Observed(observation) => observation,
        other => panic!("expected Observed, got {other:?}"),
    };
    assert_eq!(observed.entries(), created.entries());
    assert_eq!(observed.record(), created.record());
    assert_eq!(observed.guards(), [FreshRootGuardState::Absent; 2]);
    assert_eq!(observed.directory(), created.directory());
    assert!(!observed.base_sync_confirmed());
    assert!(!observed.commit_confirmed());
}

#[test]
fn real_provider_refuses_bad_bases_guards_and_existing_targets_without_changes() {
    let fixture = Fixture::new("refusals");
    let port = LinuxFreshRootPort::new();

    let missing = fixture.path("missing").join("nested");
    let request = request_for(&missing, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::BaseMissing)
    ));
    assert!(!fixture.path("missing").exists());
    assert_eq!(snapshot_tree(&fixture.root), before);

    let file_base = fixture.path("file-base");
    fs::write(&file_base, b"plain file").expect("base file");
    let request = request_for(&file_base, FIXED_RECORD);
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::BaseNotDirectory)
    ));

    let real = fixture.path("real");
    fs::create_dir(&real).expect("real dir");
    let linked = fixture.path("linked");
    symlink(&real, &linked).expect("symlink base");
    let request = request_for(&linked, FIXED_RECORD);
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::UnsafeBase)
    ));
    assert!(!real.join(TARGET).exists());

    let guard_base = fixture.path("guard-base");
    fs::create_dir(&guard_base).expect("guard base");
    fs::write(guard_base.join(GUARD_LEGACY), b"legacy guard").expect("legacy guard");
    let request = request_for(&guard_base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::GuardPresent)
    ));
    assert_eq!(snapshot_tree(&fixture.root), before);

    let existing_base = fixture.path("existing-base");
    fs::create_dir(&existing_base).expect("existing base");
    let existing = existing_base.join(TARGET);
    fs::create_dir(&existing).expect("existing target dir");
    fs::write(existing.join("sentinel.bin"), b"not ours").expect("sentinel");
    let request = request_for(&existing_base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::AlreadyPresent
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn real_provider_observe_is_read_only_and_never_confirms() {
    let fixture = Fixture::new("observe-readonly");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let port = LinuxFreshRootPort::new();
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::CreatedConfirmed(_)
    ));
    let before = snapshot_tree(&fixture.root);
    let observed = match port.observe(&request) {
        FreshRootObserveOutcome::Observed(observation) => observation,
        other => panic!("expected Observed, got {other:?}"),
    };
    assert!(!observed.base_sync_confirmed());
    assert!(!observed.commit_confirmed());
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn real_provider_record_boundary_4112_and_4113() {
    let fixture = Fixture::new("boundary");
    let base = fixture.base();
    let record = vec![0x33; 4112];
    let request = request_for(&base, &record);
    let port = LinuxFreshRootPort::new();
    match port.create(&request, &CancelFlag::new()) {
        FreshRootCreateOutcome::CreatedConfirmed(observation) => {
            let FreshRootRecordObservation::Present(file) = observation.record() else {
                panic!("record present");
            };
            assert_eq!(file.bytes().len(), 4112);
            assert_eq!(file.bytes(), record.as_slice());
        }
        other => panic!("expected CreatedConfirmed at 4112, got {other:?}"),
    }
    assert_eq!(fs::read(record_path(&base)).expect("record"), record);
    assert!(matches!(
        port.observe(&request),
        FreshRootObserveOutcome::Observed(_)
    ));

    let overlong = vec![0x33; 4113];
    fs::write(record_path(&base), &overlong).expect("overlong record");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    let corrupted = vec![0x44; 4112];
    fs::write(record_path(&base), &corrupted).expect("corrupted record");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
}

#[test]
fn real_provider_observe_rejects_corruption_permissions_and_guards() {
    let fixture = Fixture::new("observe-conflict");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let port = LinuxFreshRootPort::new();
    assert!(matches!(
        port.create(&request, &CancelFlag::new()),
        FreshRootCreateOutcome::CreatedConfirmed(_)
    ));
    let target = target_path(&base);

    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).expect("chmod target");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("restore target");

    fs::write(base.join(GUARD_MARKER), b"late marker").expect("late marker");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(base.join(GUARD_MARKER)).expect("remove marker");

    let record = record_path(&base);
    fs::remove_file(&record).expect("remove record");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    symlink("dangling-record-target", &record).expect("record symlink");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(&record).expect("remove record symlink");
    fs::create_dir(&record).expect("record directory");
    assert_eq!(
        port.observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
}

#[test]
fn real_provider_cancel_before_mkdir_has_no_side_effects() {
    let fixture = Fixture::new("cancel");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let before = snapshot_tree(&fixture.root);
    let outcome = LinuxFreshRootPort::new().create(&request, &cancel);
    assert_eq!(
        outcome,
        FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Cancelled)
    );
    assert!(!target_path(&base).exists());
    assert_eq!(snapshot_tree(&fixture.root), before);
}
