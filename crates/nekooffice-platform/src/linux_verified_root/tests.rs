//! Unit-level boundary tests for deterministic create/verify transaction
//! hooks: cancellation, mkdir-after failures, replacement, records and panic.
//! Public behavior lives in `tests/linux_verified_root.rs`.

use std::fs;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootRefusal, FreshRootRequest, ROOT_RECORD_LEAF,
};
use rustix::fs::{CWD, Mode, mkfifoat};

use crate::linux_fresh_root::BaseOpenFailure;
use crate::linux_fresh_root::create::CreatePoint;

use super::create::{
    AuthorizePoint, create_fresh_with_authorize_hook, create_fresh_with_hook,
    create_fresh_with_unconfirmed_commit,
};
use super::verify::{RecordValidation, VerifyPoint, validate_record_with_hook, verify_with_hook};
use super::{RootCurrentState, VerificationGeneration, VerifiedRootOutcome, VerifiedRootRefusal};

const TARGET: &str = "nekooffice";
const GUARD_LEGACY: &str = "dev.nekowite.app";
const GUARD_MARKER: &str = "nekooffice.migration";
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR")
                    .map(|path| PathBuf::from(path).join("nko129-platform-verified-root"))
            })
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target/nko129-platform-verified-root")
            });
        fs::create_dir_all(&tmp).expect("tmp");
        let root = tmp.join(format!(
            "nko-verified-unit-{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("fixture root");
        Self { root }
    }

    fn base(&self) -> PathBuf {
        let base = self.root.join("base");
        fs::create_dir(&base).expect("base");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("base mode");
        base
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn generation() -> VerificationGeneration {
    VerificationGeneration::new(1).expect("nonzero")
}

fn record_bytes(target: &Path) -> Vec<u8> {
    let raw = target.as_os_str().as_encoded_bytes();
    let mut bytes = Vec::with_capacity(16 + raw.len());
    bytes.extend_from_slice(b"NKOROOT\0");
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[1, 0]);
    bytes.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    bytes.extend_from_slice(raw);
    bytes
}

fn request_for(base: &Path) -> FreshRootRequest {
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        TARGET,
        GUARD_LEGACY,
        GUARD_MARKER,
        record_bytes(&base.join(TARGET)),
    )
    .expect("request")
}

fn target(base: &Path) -> PathBuf {
    base.join(TARGET)
}

fn record(base: &Path) -> PathBuf {
    target(base).join(ROOT_RECORD_LEAF)
}

fn make_existing(base: &Path) {
    fs::create_dir(target(base)).expect("target");
    fs::set_permissions(target(base), fs::Permissions::from_mode(0o700)).expect("target mode");
    fs::write(record(base), record_bytes(&target(base))).expect("record");
    fs::set_permissions(record(base), fs::Permissions::from_mode(0o600)).expect("record mode");
}

fn assert_may_have_changed(outcome: VerifiedRootOutcome) {
    assert!(
        matches!(outcome, VerifiedRootOutcome::MayHaveChanged),
        "{outcome:?}"
    );
}

fn assert_refused(outcome: VerifiedRootOutcome, expected: VerifiedRootRefusal) {
    match outcome {
        VerifiedRootOutcome::Refused(actual) => assert_eq!(actual, expected),
        other => panic!("expected Refused({expected:?}), got {other:?}"),
    }
}

fn assert_never_may_have_changed(outcome: &VerifiedRootOutcome) {
    assert!(
        !matches!(outcome, VerifiedRootOutcome::MayHaveChanged),
        "VerifyExisting must never return MayHaveChanged"
    );
}

#[test]
fn create_cancel_after_mkdir_and_after_commit_are_may_have_changed_with_residue() {
    let fixture = Fixture::new("cancel-after-mkdir");
    let base = fixture.base();
    let request = request_for(&base);
    let cancel = CancelFlag::new();
    let trigger = cancel.clone();
    let outcome = create_fresh_with_hook(&request, generation(), &cancel, move |point| {
        if point == CreatePoint::AfterMkdir {
            trigger.cancel();
        }
    });
    assert_may_have_changed(outcome);
    assert!(target(&base).is_dir());
    assert_eq!(fs::read_dir(target(&base)).expect("entries").count(), 0);

    let fixture = Fixture::new("cancel-after-commit");
    let base = fixture.base();
    let request = request_for(&base);
    let cancel = CancelFlag::new();
    let trigger = cancel.clone();
    let outcome = create_fresh_with_hook(&request, generation(), &cancel, move |point| {
        if point == CreatePoint::AfterCommit {
            trigger.cancel();
        }
    });
    assert_may_have_changed(outcome);
    assert_eq!(
        fs::read(record(&base)).expect("record"),
        request.record_bytes()
    );
}

#[test]
fn create_post_mkdir_conflict_replacement_and_panic_never_issue_a_handle() {
    let fixture = Fixture::new("post-conflict");
    let base = fixture.base();
    let request = request_for(&base);
    let target_dir = target(&base);
    let outcome =
        create_fresh_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
            if point == CreatePoint::AfterOpenTarget {
                fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o755)).expect("chmod");
            }
        });
    assert_may_have_changed(outcome);
    assert_eq!(
        fs::symlink_metadata(target(&base)).expect("meta").mode() & 0o077,
        0o055
    );

    let fixture = Fixture::new("replacement");
    let base = fixture.base();
    let request = request_for(&base);
    let target_dir = target(&base);
    let moved = base.join("moved");
    let moved_hook = moved.clone();
    let outcome =
        create_fresh_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
            if point == CreatePoint::BeforeFinalVerify {
                fs::rename(&target_dir, &moved_hook).expect("move target");
                fs::create_dir(&target_dir).expect("replace target");
                fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o700)).expect("mode");
            }
        });
    assert_may_have_changed(outcome);
    assert!(moved.join(ROOT_RECORD_LEAF).is_file());
    assert_eq!(fs::read_dir(target(&base)).expect("replacement").count(), 0);

    let fixture = Fixture::new("panic");
    let base = fixture.base();
    let request = request_for(&base);
    let outcome = create_fresh_with_hook(&request, generation(), &CancelFlag::new(), |point| {
        if point == CreatePoint::AfterMkdir {
            panic!("injected post-mkdir panic");
        }
    });
    assert_may_have_changed(outcome);
    assert!(target(&base).is_dir());
}

#[test]
fn create_record_symlink_or_fifo_after_open_is_may_have_changed_without_cleanup() {
    for fifo in [false, true] {
        let fixture = Fixture::new(if fifo { "record-fifo" } else { "record-link" });
        let base = fixture.base();
        let request = request_for(&base);
        let target_dir = target(&base);
        let outcome =
            create_fresh_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
                if point == CreatePoint::AfterOpenTarget {
                    let path = target_dir.join(ROOT_RECORD_LEAF);
                    if fifo {
                        mkfifoat(CWD, &path, Mode::RUSR | Mode::WUSR).expect("fifo");
                    } else {
                        symlink("missing-record", &path).expect("symlink");
                    }
                }
            });
        assert_may_have_changed(outcome);
        let entry = fs::symlink_metadata(record(&base)).expect("residue");
        if fifo {
            assert!(entry.file_type().is_fifo());
        } else {
            assert!(entry.file_type().is_symlink());
        }
    }
}

#[test]
fn verify_cancel_replacement_record_mutation_and_panic_have_no_handle_or_may_have_changed() {
    let fixture = Fixture::new("verify-cancel");
    let base = fixture.base();
    make_existing(&base);
    let request = request_for(&base);
    let cancel = CancelFlag::new();
    let trigger = cancel.clone();
    let outcome = verify_with_hook(&request, generation(), &cancel, move |point| {
        if point == VerifyPoint::AfterOpenTarget {
            trigger.cancel();
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::Cancelled);

    let fixture = Fixture::new("verify-replace");
    let base = fixture.base();
    make_existing(&base);
    let request = request_for(&base);
    let target_dir = target(&base);
    let moved = base.join("moved");
    let outcome = verify_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
        if point == VerifyPoint::BeforeFinalVerify {
            fs::rename(&target_dir, &moved).expect("move");
            fs::create_dir(&target_dir).expect("replace");
            fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o700)).expect("mode");
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::TargetUnsafe);

    let fixture = Fixture::new("verify-mutate");
    let base = fixture.base();
    make_existing(&base);
    let request = request_for(&base);
    let record_path = record(&base);
    let outcome = verify_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
        if point == VerifyPoint::AfterReadRecord {
            fs::write(&record_path, b"mutated").expect("mutate record");
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::RecordMismatch);

    let fixture = Fixture::new("verify-panic");
    let base = fixture.base();
    make_existing(&base);
    let request = request_for(&base);
    let outcome = verify_with_hook(&request, generation(), &CancelFlag::new(), |point| {
        if point == VerifyPoint::AfterOpenTarget {
            panic!("injected verify panic");
        }
    });
    assert_never_may_have_changed(&outcome);
    assert!(matches!(outcome, VerifiedRootOutcome::Indeterminate));
}

#[test]
fn create_cancel_after_created_and_authorize_panic_are_may_have_changed() {
    for point in [
        AuthorizePoint::Entry,
        AuthorizePoint::AfterChecks,
        AuthorizePoint::BeforeFromParts,
    ] {
        let fixture = Fixture::new("authorize-cancel");
        let base = fixture.base();
        let request = request_for(&base);
        let cancel = CancelFlag::new();
        let trigger = cancel.clone();
        let outcome =
            create_fresh_with_authorize_hook(&request, generation(), &cancel, move |current| {
                if current == point {
                    trigger.cancel();
                }
            });
        assert_may_have_changed(outcome);
        assert_eq!(
            fs::read(record(&base)).expect("record"),
            request.record_bytes()
        );
    }

    let fixture = Fixture::new("authorize-panic");
    let base = fixture.base();
    let request = request_for(&base);
    let outcome =
        create_fresh_with_authorize_hook(&request, generation(), &CancelFlag::new(), |point| {
            if point == AuthorizePoint::AfterChecks {
                panic!("injected authorize panic");
            }
        });
    assert_may_have_changed(outcome);
    assert!(record(&base).is_file());
}

#[test]
fn create_base_rename_or_replacement_during_transaction_is_may_have_changed() {
    for point in [CreatePoint::AfterMkdir, CreatePoint::AfterOpenTarget] {
        let fixture = Fixture::new("base-rename");
        let base = fixture.base();
        let moved = fixture.root.join("moved-base");
        let request = request_for(&base);
        let base_hook = base.clone();
        let moved_hook = moved.clone();
        let outcome =
            create_fresh_with_hook(&request, generation(), &CancelFlag::new(), move |current| {
                if current == point {
                    fs::rename(&base_hook, &moved_hook).expect("rename base");
                }
            });
        assert_may_have_changed(outcome);
        assert!(!base.exists());
        assert!(moved.join(TARGET).join(ROOT_RECORD_LEAF).is_file());
    }

    let fixture = Fixture::new("base-replace");
    let base = fixture.base();
    let moved = fixture.root.join("moved-base");
    let request = request_for(&base);
    let base_hook = base.clone();
    let moved_hook = moved.clone();
    let outcome =
        create_fresh_with_hook(&request, generation(), &CancelFlag::new(), move |current| {
            if current == CreatePoint::AfterOpenTarget {
                fs::rename(&base_hook, &moved_hook).expect("rename base");
                fs::create_dir(&base_hook).expect("replace base");
                fs::set_permissions(&base_hook, fs::Permissions::from_mode(0o700))
                    .expect("base mode");
            }
        });
    assert_may_have_changed(outcome);
    assert!(moved.join(TARGET).join(ROOT_RECORD_LEAF).is_file());
    assert!(base.is_dir());
    assert!(!target(&base).exists());
}

#[test]
fn create_unknown_or_reconcile_after_commit_is_may_have_changed() {
    for label in ["unknown", "reconcile"] {
        let fixture = Fixture::new(label);
        let base = fixture.base();
        let request = request_for(&base);
        let outcome =
            create_fresh_with_unconfirmed_commit(&request, generation(), &CancelFlag::new());
        assert_may_have_changed(outcome);
        assert_eq!(
            fs::read(record(&base)).expect("record"),
            request.record_bytes(),
            "{label}"
        );
    }
}

#[test]
fn verify_cancel_after_final_base_identity_is_cancelled() {
    let fixture = Fixture::new("verify-final-cancel");
    let base = fixture.base();
    make_existing(&base);
    let request = request_for(&base);
    let cancel = CancelFlag::new();
    let trigger = cancel.clone();
    let outcome = verify_with_hook(&request, generation(), &cancel, move |point| {
        if point == VerifyPoint::AfterFinalBaseIdentity {
            trigger.cancel();
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::Cancelled);
}

#[test]
fn verify_base_rename_or_replacement_after_open_target_is_refused() {
    let fixture = Fixture::new("verify-base-rename");
    let base = fixture.base();
    make_existing(&base);
    let moved = fixture.root.join("moved-base");
    let request = request_for(&base);
    let base_hook = base.clone();
    let outcome = verify_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
        if point == VerifyPoint::AfterOpenTarget {
            fs::rename(&base_hook, &moved).expect("rename base");
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::BaseMissing);

    let fixture = Fixture::new("verify-base-replace");
    let base = fixture.base();
    make_existing(&base);
    let moved = fixture.root.join("moved-base");
    let request = request_for(&base);
    let base_hook = base.clone();
    let outcome = verify_with_hook(&request, generation(), &CancelFlag::new(), move |point| {
        if point == VerifyPoint::AfterOpenTarget {
            fs::rename(&base_hook, &moved).expect("rename base");
            fs::create_dir(&base_hook).expect("replace base");
            fs::set_permissions(&base_hook, fs::Permissions::from_mode(0o700)).expect("base mode");
            make_existing(&base_hook);
        }
    });
    assert_never_may_have_changed(&outcome);
    assert_refused(outcome, VerifiedRootRefusal::TargetUnsafe);
}

#[test]
fn same_length_record_rewrite_between_read_and_post_stat_is_invalid() {
    let fixture = Fixture::new("record-signature");
    let base = fixture.base();
    make_existing(&base);
    let root_fd = OwnedFd::from(fs::File::open(target(&base)).expect("open target"));
    let expected = fs::read(record(&base)).expect("record");
    let mut rewritten = expected.clone();
    rewritten[16] ^= 0xff;
    let record_path = record(&base);
    let result = validate_record_with_hook(&root_fd, &expected, move |_| {
        fs::write(&record_path, &rewritten).expect("same-size rewrite");
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&record_path)
            .expect("open record");
        let times = fs::FileTimes::new().set_modified(SystemTime::now() + Duration::from_secs(5));
        file.set_times(times).expect("touch mtime");
    });
    assert_eq!(result, RecordValidation::Invalid);
}

#[test]
fn verified_root_creation_still_works_without_hook_and_currentness_is_current() {
    let fixture = Fixture::new("normal");
    let base = fixture.base();
    let request = request_for(&base);
    let outcome = create_fresh_with_hook(
        &request,
        generation(),
        &CancelFlag::new(),
        |_: CreatePoint| {},
    );
    let root = match outcome {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("expected Authorized, got {other:?}"),
    };
    assert_eq!(root.generation(), generation());
    assert_eq!(
        super::current::check_current(&root),
        RootCurrentState::Current
    );
}

#[test]
fn base_and_guard_refusal_mapping_is_finite_and_ignores_io_details() {
    use super::verify::base_refusal;
    assert_eq!(
        base_refusal(BaseOpenFailure::Missing),
        VerifiedRootRefusal::BaseMissing
    );
    assert_eq!(
        base_refusal(BaseOpenFailure::NotDirectory),
        VerifiedRootRefusal::BaseNotDirectory
    );
    assert_eq!(
        base_refusal(BaseOpenFailure::PermissionDenied),
        VerifiedRootRefusal::BasePermissionDenied
    );
    assert_eq!(
        base_refusal(BaseOpenFailure::Unavailable),
        VerifiedRootRefusal::BaseUnavailable
    );
    assert_eq!(
        base_refusal(BaseOpenFailure::UnsafeBase),
        VerifiedRootRefusal::UnsafeBase
    );
    assert_eq!(
        base_refusal(BaseOpenFailure::Unsupported),
        VerifiedRootRefusal::Unsupported
    );
    let mapped = [
        FreshRootRefusal::BaseMissing,
        FreshRootRefusal::BaseNotDirectory,
        FreshRootRefusal::BasePermissionDenied,
        FreshRootRefusal::BaseUnavailable,
        FreshRootRefusal::UnsafeBase,
        FreshRootRefusal::Unsupported,
        FreshRootRefusal::GuardPresent,
        FreshRootRefusal::Cancelled,
    ];
    for reason in mapped {
        let _ = super::create::map_fresh_refusal(reason);
    }
}
