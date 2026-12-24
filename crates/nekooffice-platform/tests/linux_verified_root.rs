//! NKO-129/118/119 public Linux VerifiedRoot adapter tests.
//! Fixtures live only under Cargo's target temp directory; no test touches
//! user data, real XDG directories or the legacy roots.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_platform::{
    LinuxFreshRootPort, LinuxVerifiedRootPort, RootCurrentState, UnavailableVerifiedRootPort,
    VerificationGeneration, VerifiedRootOutcome, VerifiedRootPort, VerifiedRootRefusal,
};
use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootPort, FreshRootRequest, ROOT_RECORD_LEAF,
};
use rustix::fs::{CWD, Mode, mkfifoat};
use rustix::process::geteuid;

const TARGET: &str = "nekooffice";
const GUARD_LEGACY: &str = "dev.nekowite.app";
const GUARD_MARKER: &str = "nekooffice.migration";
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&tmp).expect("target tmpdir");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = tmp.join(format!(
            "nko-verified-root-{label}-{}-{nanos}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("fixture root");
        Self { root }
    }

    fn base(&self) -> PathBuf {
        let base = self.root.join("base");
        fs::create_dir(&base).expect("fixture base");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("base mode");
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

fn generation(value: u64) -> VerificationGeneration {
    VerificationGeneration::new(value).expect("nonzero generation")
}

fn record_bytes(target: &Path) -> Vec<u8> {
    let raw = target.as_os_str().as_encoded_bytes();
    let mut bytes = Vec::with_capacity(16 + raw.len());
    bytes.extend_from_slice(b"NKOROOT\0");
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.push(1);
    bytes.push(0);
    bytes.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    bytes.extend_from_slice(raw);
    bytes
}

fn request_for(base: &Path, record: &[u8]) -> FreshRootRequest {
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        TARGET,
        GUARD_LEGACY,
        GUARD_MARKER,
        record.to_vec(),
    )
    .expect("request")
}

fn request_for_target(base: &Path) -> FreshRootRequest {
    let record = record_bytes(&base.join(TARGET));
    request_for(base, &record)
}

fn port() -> LinuxVerifiedRootPort {
    LinuxVerifiedRootPort::new()
}

fn target_path(base: &Path) -> PathBuf {
    base.join(TARGET)
}

fn record_path(base: &Path) -> PathBuf {
    target_path(base).join(ROOT_RECORD_LEAF)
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

fn snapshot_tree(root: &Path) -> Vec<(PathBuf, u32, Vec<u8>)> {
    fn visit(path: &Path, out: &mut Vec<(PathBuf, u32, Vec<u8>)>) {
        let metadata = fs::symlink_metadata(path).expect("metadata");
        let mode = metadata.mode();
        if metadata.file_type().is_dir() {
            out.push((path.to_path_buf(), mode, Vec::new()));
            let mut children = fs::read_dir(path)
                .expect("read dir")
                .map(|entry| entry.expect("entry").path())
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                visit(&child, out);
            }
        } else if metadata.file_type().is_file() {
            out.push((path.to_path_buf(), mode, fs::read(path).expect("bytes")));
        } else {
            out.push((path.to_path_buf(), mode, Vec::new()));
        }
    }
    let mut out = Vec::new();
    visit(root, &mut out);
    out
}

fn make_existing_root(base: &Path) {
    let target = target_path(base);
    fs::create_dir(&target).expect("target");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("target mode");
    let record = record_path(base);
    fs::write(&record, record_bytes(&target)).expect("record");
    fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).expect("record mode");
}

fn refused(outcome: VerifiedRootOutcome) -> VerifiedRootRefusal {
    match outcome {
        VerifiedRootOutcome::Refused(refusal) => refusal,
        other => panic!("expected Refused, got {other:?}"),
    }
}

type RecordMutation = (&'static str, fn(&Path), VerifiedRootRefusal);

#[test]
fn create_success_holds_root_identity_and_only_record_with_safe_modes() {
    let fixture = Fixture::new("create-ok");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(7), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    assert_eq!(root.generation(), generation(7));
    let metadata = fs::symlink_metadata(target_path(&base)).expect("target metadata");
    assert_eq!(root.identity().dev(), metadata.dev());
    assert_eq!(root.identity().ino(), metadata.ino());
    assert_eq!(root.identity().uid(), metadata.uid());
    assert_eq!(root.identity().mode(), metadata.mode());
    assert!(root.identity().uid() == geteuid().as_raw());
    assert!(root.identity().mode() & 0o077 == 0);
    let record = fs::symlink_metadata(record_path(&base)).expect("record metadata");
    assert!(record.file_type().is_file());
    assert_eq!(record.uid(), geteuid().as_raw());
    assert!(record.mode() & 0o077 == 0);
    assert_eq!(
        fs::read(record_path(&base)).expect("record bytes"),
        request.record_bytes()
    );
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);
    assert_eq!(port().check_current(&root), RootCurrentState::Current);
    let debug = format!("{root:?}");
    assert!(!debug.contains(base.to_string_lossy().as_ref()));
    assert!(!debug.contains("OwnedFd"));
}

#[test]
fn create_refuses_existing_guard_and_missing_base_without_changes() {
    let fixture = Fixture::new("create-refusals");
    let base = fixture.base();
    let request = request_for_target(&base);
    fs::write(target_path(&base), b"existing").expect("existing target");
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::AlreadyPresent
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
    fs::remove_file(target_path(&base)).expect("remove target");
    symlink("missing-target", target_path(&base)).expect("target symlink");
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::AlreadyPresent
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
    fs::remove_file(target_path(&base)).expect("remove target symlink");
    mkfifoat(CWD, target_path(&base), Mode::RUSR | Mode::WUSR).expect("target fifo");
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::AlreadyPresent
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
    fs::remove_file(target_path(&base)).expect("remove target fifo");

    fs::write(base.join(GUARD_LEGACY), b"legacy").expect("guard");
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::GuardPresent
    );
    assert_eq!(snapshot_tree(&fixture.root), before);

    let absent = fixture.path("absent").join("nested");
    let request = request_for_target(&absent);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::BaseMissing
    );
    assert!(!fixture.path("absent").exists());

    let file_base = fixture.path("base-file");
    fs::write(&file_base, b"file").expect("base file");
    let request = request_for_target(&file_base);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::BaseNotDirectory
    );

    let real = fixture.path("real");
    fs::create_dir(&real).expect("real base");
    let link = fixture.path("base-link");
    symlink(&real, &link).expect("base link");
    let request = request_for_target(&link);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::UnsafeBase
    );
    assert!(!real.join(TARGET).exists());
}

#[test]
fn create_refuses_permission_denied_base_without_creating_target() {
    let fixture = Fixture::new("create-perm");
    let base = fixture.base();
    let request = request_for_target(&base);
    fs::set_permissions(&base, fs::Permissions::from_mode(0o000)).expect("lock base");
    if geteuid().as_raw() == 0 {
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
        eprintln!("BLOCKED: euid 0 bypasses directory permission refusal (create)");
        return;
    }
    let outcome = port().create_fresh(&request, generation(1), &CancelFlag::new());
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
    assert_eq!(refused(outcome), VerifiedRootRefusal::BasePermissionDenied);
    assert!(!target_path(&base).exists());
}

#[test]
fn create_pre_cancel_and_concurrent_create_never_overwrite() {
    let fixture = Fixture::new("create-cancel");
    let base = fixture.base();
    let request = request_for_target(&base);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let before = snapshot_tree(&fixture.root);
    assert_eq!(
        refused(port().create_fresh(&request, generation(1), &cancel)),
        VerifiedRootRefusal::Cancelled
    );
    assert_eq!(snapshot_tree(&fixture.root), before);

    let fixture = Fixture::new("create-concurrent");
    let base = fixture.base();
    let request = request_for_target(&base);
    let outcomes = std::thread::scope(|scope| {
        let first =
            scope.spawn(|| port().create_fresh(&request, generation(1), &CancelFlag::new()));
        let second =
            scope.spawn(|| port().create_fresh(&request, generation(2), &CancelFlag::new()));
        vec![first.join().expect("first"), second.join().expect("second")]
    });
    let authorized = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, VerifiedRootOutcome::Authorized(_)))
        .count();
    let refused = outcomes
        .iter()
        .filter(|outcome| {
            matches!(
                outcome,
                VerifiedRootOutcome::Refused(VerifiedRootRefusal::AlreadyPresent)
            )
        })
        .count();
    assert_eq!((authorized, refused), (1, 1), "{outcomes:?}");
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);
}

#[test]
fn verify_existing_accepts_future_files_and_does_not_write() {
    let fixture = Fixture::new("verify-ok");
    let base = fixture.base();
    make_existing_root(&base);
    fs::write(target_path(&base).join("settings.json"), b"future settings").expect("future file");
    fs::create_dir(target_path(&base).join("notes")).expect("future dir");
    fs::write(target_path(&base).join("notes/sentinel"), b"keep").expect("sentinel");
    let request = request_for_target(&base);
    let before = snapshot_tree(&fixture.root);
    let root = match port().verify_existing(&request, generation(4), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    assert_eq!(root.generation(), generation(4));
    let metadata = fs::symlink_metadata(target_path(&base)).expect("target metadata");
    assert_eq!(root.identity().ino(), metadata.ino());
    assert_eq!(root.identity().dev(), metadata.dev());
    assert_eq!(snapshot_tree(&fixture.root), before);
    assert_eq!(port().check_current(&root), RootCurrentState::Current);
}

#[test]
fn verify_refuses_missing_unsafe_records_and_guards_without_may_have_changed() {
    let fixture = Fixture::new("verify-refusals");
    let base = fixture.base();
    let request = request_for_target(&base);
    let outcome = port().verify_existing(&request, generation(1), &CancelFlag::new());
    assert_eq!(refused(outcome), VerifiedRootRefusal::TargetMissing);

    // Apply each mutation in an isolated fixture to keep failures independent.
    let cases: Vec<RecordMutation> = vec![
        (
            "missing",
            |b| {
                let _ = fs::remove_file(record_path(b));
            },
            VerifiedRootRefusal::RecordInvalid,
        ),
        (
            "truncated",
            |b| {
                let _ = fs::write(record_path(b), b"truncated");
            },
            VerifiedRootRefusal::RecordMismatch,
        ),
        (
            "schema",
            |b| {
                let mut bytes = record_bytes(&target_path(b));
                bytes[10] = 9;
                let _ = fs::write(record_path(b), bytes);
            },
            VerifiedRootRefusal::RecordMismatch,
        ),
        (
            "target",
            |b| {
                let bytes = record_bytes(&target_path(b).with_file_name("wrong"));
                let _ = fs::write(record_path(b), bytes);
            },
            VerifiedRootRefusal::RecordMismatch,
        ),
        (
            "record-dir",
            |b| {
                let _ = fs::remove_file(record_path(b));
                let _ = fs::create_dir(record_path(b));
            },
            VerifiedRootRefusal::RecordInvalid,
        ),
        (
            "record-link",
            |b| {
                let _ = fs::remove_file(record_path(b));
                let _ = symlink("missing", record_path(b));
            },
            VerifiedRootRefusal::RecordInvalid,
        ),
        (
            "record-fifo",
            |b| {
                let _ = fs::remove_file(record_path(b));
                let _ = mkfifoat(CWD, record_path(b), Mode::RUSR | Mode::WUSR);
            },
            VerifiedRootRefusal::RecordInvalid,
        ),
        (
            "record-mode",
            |b| {
                let _ = fs::set_permissions(record_path(b), fs::Permissions::from_mode(0o644));
            },
            VerifiedRootRefusal::RecordInvalid,
        ),
        (
            "dir-mode",
            |b| {
                let _ = fs::set_permissions(target_path(b), fs::Permissions::from_mode(0o755));
            },
            VerifiedRootRefusal::TargetUnsafe,
        ),
    ];
    for (label, mutate, expected) in cases {
        let fixture = Fixture::new(label);
        let base = fixture.base();
        make_existing_root(&base);
        mutate(&base);
        let request = request_for_target(&base);
        let before = snapshot_tree(&fixture.root);
        let outcome = port().verify_existing(&request, generation(1), &CancelFlag::new());
        assert!(!matches!(outcome, VerifiedRootOutcome::MayHaveChanged));
        match outcome {
            VerifiedRootOutcome::Refused(actual) => {
                assert_eq!(actual, expected, "{label}");
            }
            other => panic!("{label}: expected Refused({expected:?}), got {other:?}"),
        }
        assert_eq!(snapshot_tree(&fixture.root), before, "{label}");
    }

    let fixture = Fixture::new("verify-guard");
    let base = fixture.base();
    make_existing_root(&base);
    fs::write(base.join(GUARD_MARKER), b"marker").expect("marker");
    let request = request_for_target(&base);
    assert_eq!(
        refused(port().verify_existing(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::GuardPresent
    );
}

#[test]
fn verify_refuses_target_symlink_and_guard_symlink() {
    let fixture = Fixture::new("verify-target-link");
    let base = fixture.base();
    let real = fixture.path("real-root");
    fs::create_dir(&real).expect("real root");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).expect("real mode");
    let request = request_for_target(&base);
    fs::write(real.join(ROOT_RECORD_LEAF), request.record_bytes()).expect("record");
    fs::set_permissions(
        real.join(ROOT_RECORD_LEAF),
        fs::Permissions::from_mode(0o600),
    )
    .expect("record mode");
    symlink(&real, target_path(&base)).expect("target symlink");
    let outcome = port().verify_existing(&request, generation(1), &CancelFlag::new());
    assert_eq!(refused(outcome), VerifiedRootRefusal::TargetUnsafe);

    let fixture = Fixture::new("verify-guard-link");
    let base = fixture.base();
    make_existing_root(&base);
    symlink("missing-guard", base.join(GUARD_LEGACY)).expect("guard symlink");
    let request = request_for_target(&base);
    let outcome = port().verify_existing(&request, generation(1), &CancelFlag::new());
    assert_eq!(refused(outcome), VerifiedRootRefusal::GuardPresent);
}

#[test]
fn verify_refuses_unsafe_base_and_permission_without_changes() {
    let fixture = Fixture::new("verify-base");
    let absent = fixture.path("absent");
    let request = request_for_target(&absent);
    assert_eq!(
        refused(port().verify_existing(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::BaseMissing
    );
    let real = fixture.path("real");
    fs::create_dir(&real).expect("real");
    let link = fixture.path("link");
    symlink(&real, &link).expect("link");
    let request = request_for_target(&link);
    assert_eq!(
        refused(port().verify_existing(&request, generation(1), &CancelFlag::new())),
        VerifiedRootRefusal::UnsafeBase
    );

    let fixture = Fixture::new("verify-perm");
    let base = fixture.base();
    make_existing_root(&base);
    fs::set_permissions(&base, fs::Permissions::from_mode(0o000)).expect("lock base");
    let request = request_for_target(&base);
    if geteuid().as_raw() == 0 {
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
        eprintln!("BLOCKED: euid 0 bypasses directory permission refusal (verify)");
        return;
    }
    let outcome = port().verify_existing(&request, generation(1), &CancelFlag::new());
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
    assert_eq!(refused(outcome), VerifiedRootRefusal::BasePermissionDenied);
}

#[test]
fn check_current_is_read_only_and_becomes_stale_on_moves_replacement_record_and_guards() {
    let fixture = Fixture::new("current");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(3), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    let before = snapshot_tree(&fixture.root);
    assert_eq!(port().check_current(&root), RootCurrentState::Current);
    assert_eq!(snapshot_tree(&fixture.root), before);

    let moved = base.join("moved-record");
    fs::write(&moved, b"changed bytes").expect("write changed");
    fs::rename(&moved, record_path(&base)).expect("replace record");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-guard");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    fs::write(base.join(GUARD_LEGACY), b"guard").expect("guard");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-move");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    let target = target_path(&base);
    fs::rename(&target, base.join("old-target")).expect("move target");
    make_existing_root(&base);
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-record-mode");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    fs::set_permissions(record_path(&base), fs::Permissions::from_mode(0o644))
        .expect("record mode");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-base-link");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    let real = fixture.path("real-base");
    fs::rename(&base, &real).expect("move base");
    symlink(&real, &base).expect("symlink base");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);
}

#[test]
fn check_current_is_stale_on_missing_record_root_mode_and_unreadable_path() {
    let fixture = Fixture::new("current-missing-record");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    fs::remove_file(record_path(&base)).expect("remove record");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-root-mode");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    fs::set_permissions(target_path(&base), fs::Permissions::from_mode(0o755))
        .expect("target mode");
    assert_eq!(port().check_current(&root), RootCurrentState::Stale);

    let fixture = Fixture::new("current-unreadable");
    let base = fixture.base();
    let request = request_for_target(&base);
    let root = match port().create_fresh(&request, generation(1), &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    fs::set_permissions(&base, fs::Permissions::from_mode(0o000)).expect("lock base");
    if geteuid().as_raw() == 0 {
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
        eprintln!("BLOCKED: euid 0 bypasses path-permission currentness check");
    } else {
        let state = port().check_current(&root);
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore");
        assert_eq!(state, RootCurrentState::Stale);
    }
}

#[test]
fn unavailable_port_fails_closed_and_generation_rejects_zero() {
    assert!(VerificationGeneration::new(0).is_none());
    let one = generation(1);
    assert_eq!(one.get(), 1);
    let fixture = Fixture::new("unavailable");
    let base = fixture.base();
    let request = request_for_target(&base);
    assert_eq!(
        refused(UnavailableVerifiedRootPort.create_fresh(&request, one, &CancelFlag::new())),
        VerifiedRootRefusal::Unavailable
    );
    assert_eq!(
        refused(UnavailableVerifiedRootPort.verify_existing(&request, one, &CancelFlag::new())),
        VerifiedRootRefusal::Unavailable
    );
    let root = match port().create_fresh(&request, one, &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    assert_eq!(
        UnavailableVerifiedRootPort.check_current(&root),
        RootCurrentState::Stale
    );
}

#[test]
fn old_fresh_root_port_still_creates_limited_structure_and_new_port_can_verify_it() {
    let fixture = Fixture::new("old-regression");
    let base = fixture.base();
    let request = request_for_target(&base);
    let outcome = LinuxFreshRootPort::new().create(&request, &CancelFlag::new());
    assert!(matches!(
        outcome,
        FreshRootCreateOutcome::CreatedConfirmed(_)
    ));
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);
    assert_eq!(
        fs::read(record_path(&base)).expect("record"),
        request.record_bytes()
    );
    assert!(matches!(
        port().verify_existing(&request, generation(1), &CancelFlag::new()),
        VerifiedRootOutcome::Authorized(_)
    ));
}
