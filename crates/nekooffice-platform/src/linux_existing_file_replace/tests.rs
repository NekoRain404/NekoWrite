//! Internal seam tests: errno mappings, scripted fault injection, cancellation
//! boundaries, panic handling, rename-error classification and dev/ino cleanup.
//! Real-disk end-to-end behaviour through the public port lives in
//! `tests/linux_existing_file_replace.rs`.

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome as Outcome, ExistingFileReplaceRequest,
};
use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
};
use rustix::fs::fstat;
use rustix::io::Errno;

use super::publish;
use super::temp;
use super::{Env, HookPoint, RenameFault, TestFaults, XattrQuery};
use crate::LinuxSelectedFilePort;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko-platform-unit/nko-existing-replace");
        fs::create_dir_all(&base).expect("unit root");
        let base = fs::canonicalize(&base).expect("canonical unit root");
        let root = base.join(format!(
            "{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&root).expect("fixture dir");
        Self { root }
    }

    fn path(&self) -> PathBuf {
        self.root.join("note.md")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn target(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target")
}

fn baseline_for(path: &Path, old_bytes: &[u8]) -> CreatedFileBaseline {
    let write_request =
        SelectedFileWriteRequest::new(target(path), old_bytes.to_vec(), 1).expect("write request");
    let creation = LinuxSelectedFilePort::new()
        .write_new_file_with_baseline(&write_request, &CancelFlag::new());
    creation.created_baseline().expect("baseline").clone()
}

fn request_for(
    path: &Path,
    old_bytes: &[u8],
    new_bytes: &[u8],
    attempt: u64,
) -> ExistingFileReplaceRequest {
    let baseline = baseline_for(path, old_bytes);
    ExistingFileReplaceRequest::new(target(path), baseline, new_bytes.to_vec(), attempt)
        .expect("replace request")
}

fn case(
    label: &str,
    old: &[u8],
    new: &[u8],
    attempt: u64,
) -> (Fixture, PathBuf, ExistingFileReplaceRequest) {
    let fixture = Fixture::new(label);
    let path = fixture.path();
    let request = request_for(&path, old, new, attempt);
    (fixture, path, request)
}

fn run_with(
    request: &ExistingFileReplaceRequest,
    cancel: &CancelFlag,
    faults: &mut TestFaults,
    hook: &mut dyn FnMut(HookPoint),
) -> Outcome {
    let mut env = Env::with_faults(hook, faults);
    publish::replace_with_env(request, cancel, &mut env)
}

macro_rules! faults {
    ($($field:ident: $value:expr),* $(,)?) => {
        TestFaults { $($field: $value,)* ..TestFaults::default() }
    };
}

fn run_faults(request: &ExistingFileReplaceRequest, faults: &mut TestFaults) -> Outcome {
    let mut hook = |_: HookPoint| {};
    run_with(request, &CancelFlag::new(), faults, &mut hook)
}

fn run_hook(request: &ExistingFileReplaceRequest, hook: &mut dyn FnMut(HookPoint)) -> Outcome {
    let mut faults = TestFaults::default();
    run_with(request, &CancelFlag::new(), &mut faults, hook)
}

fn names(dir: &Path) -> Vec<String> {
    let mut out = fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    out.sort();
    out
}

fn assert_clean_target(path: &Path, expected: &[u8]) {
    assert_eq!(fs::read(path).expect("target bytes"), expected);
    assert_eq!(
        names(path.parent().expect("parent")),
        vec!["note.md".to_owned()]
    );
}

fn old_copy_names(dir: &Path) -> Vec<String> {
    names(dir)
        .into_iter()
        .filter(|name| name.starts_with(".nko-replace-old-"))
        .collect()
}

fn new_copy_names(dir: &Path) -> Vec<String> {
    names(dir)
        .into_iter()
        .filter(|name| name.starts_with(".nko-replace-new-"))
        .collect()
}

#[test]
fn parent_open_validation_and_xattr_faults_keep_target_unchanged() {
    let (_fixture, path, request) = case("parent-faults", b"old", b"new", 2);

    for (error, expected) in [
        (Errno::NOENT, Outcome::ParentMissing),
        (Errno::NOTDIR, Outcome::ParentNotDirectory),
        (Errno::LOOP, Outcome::UnsafePath),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::IO, Outcome::Unavailable),
    ] {
        let mut faults = faults!(parent_open: Some(error));
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_clean_target(&path, b"old");
    }

    let mut faults = faults!(parent_fstat: Some(Errno::ACCESS));
    assert_eq!(run_faults(&request, &mut faults), Outcome::PermissionDenied);
    assert_clean_target(&path, b"old");

    for (override_value, expected) in [
        (Some(Ok(0x0102_1994)), Outcome::Unsupported),
        (Some(Err(Errno::NOSYS)), Outcome::Unsupported),
        (Some(Err(Errno::IO)), Outcome::Unavailable),
    ] {
        let mut faults = faults!(parent_fstatfs: override_value);
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_clean_target(&path, b"old");
    }

    for (query, expected) in [
        (
            XattrQuery::Names(b"system.posix_acl_default\0".to_vec()),
            Outcome::UnsafeParent,
        ),
        (XattrQuery::Error(Errno::NOSYS), Outcome::Unsupported),
        (XattrQuery::Error(Errno::ACCESS), Outcome::PermissionDenied),
        (XattrQuery::Error(Errno::IO), Outcome::Failed),
    ] {
        let mut faults = faults!(parent_xattr: Some(query));
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_clean_target(&path, b"old");
    }
}

#[test]
fn target_phase_faults_map_to_frozen_outcomes() {
    let (_fixture, path, request) = case("target-faults", b"old", b"new", 2);

    for (faults, expected) in [
        (faults!(target_stat: Some(Errno::LOOP)), Outcome::UnsafePath),
        (faults!(target_stat: Some(Errno::NOENT)), Outcome::Missing),
        (
            faults!(target_stat: Some(Errno::PERM)),
            Outcome::PermissionDenied,
        ),
        (faults!(target_stat: Some(Errno::IO)), Outcome::Failed),
        (faults!(target_open: Some(Errno::LOOP)), Outcome::UnsafePath),
        (faults!(target_open: Some(Errno::NOENT)), Outcome::Missing),
        (faults!(target_open: Some(Errno::IO)), Outcome::Failed),
        (
            faults!(target_fstat: Some(Errno::ACCESS)),
            Outcome::PermissionDenied,
        ),
        (faults!(target_fstat: Some(Errno::IO)), Outcome::Failed),
        (faults!(target_read: true), Outcome::Failed),
        (
            faults!(target_fd_xattr: Some(XattrQuery::Names(b"user.x\0".to_vec()))),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(target_path_xattr: Some(XattrQuery::Names(b"security.selinux\0".to_vec()))),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(target_fd_xattr: Some(XattrQuery::Error(Errno::NOSYS))),
            Outcome::Unsupported,
        ),
        (
            faults!(target_path_xattr: Some(XattrQuery::Error(Errno::ACCESS))),
            Outcome::PermissionDenied,
        ),
        (
            faults!(target_fd_xattr: Some(XattrQuery::Error(Errno::IO))),
            Outcome::Failed,
        ),
    ] {
        let mut faults = faults;
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_clean_target(&path, b"old");
    }
}

#[test]
fn old_copy_failures_clean_only_this_attempt() {
    let (fixture, path, request) = case("old-faults", b"old bytes", b"new bytes", 2);
    let decoy = fixture.root.join(".nko-replace-old-1-999-0");
    fs::write(&decoy, b"decoy").expect("decoy");

    for (faults, expected) in [
        (
            faults!(old_create: Some(Errno::NOSPC)),
            Outcome::RecoveryFailed,
        ),
        (
            faults!(old_create: Some(Errno::DQUOT)),
            Outcome::RecoveryFailed,
        ),
        (
            faults!(old_create: Some(Errno::IO)),
            Outcome::RecoveryFailed,
        ),
        (
            faults!(old_create: Some(Errno::PERM)),
            Outcome::PermissionDenied,
        ),
        (
            faults!(old_create: Some(Errno::NOSYS)),
            Outcome::Unsupported,
        ),
        (faults!(old_write: true), Outcome::RecoveryFailed),
        (
            faults!(old_fsync: Some(Errno::NOSPC)),
            Outcome::RecoveryFailed,
        ),
        (
            faults!(old_fsync: Some(Errno::DQUOT)),
            Outcome::RecoveryFailed,
        ),
        (faults!(old_fsync: Some(Errno::IO)), Outcome::RecoveryFailed),
        (
            faults!(old_xattr: Some(XattrQuery::Names(b"user.x\0".to_vec()))),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(old_xattr: Some(XattrQuery::Error(Errno::NOSYS))),
            Outcome::Unsupported,
        ),
    ] {
        let mut faults = faults;
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_eq!(fs::read(&path).expect("target"), b"old bytes");
        assert_eq!(
            names(&fixture.root),
            vec![".nko-replace-old-1-999-0".to_owned(), "note.md".to_owned()]
        );
        assert_eq!(fs::read(&decoy).expect("decoy"), b"decoy");
    }
}

#[test]
fn candidate_failures_clean_both_temps_and_keep_target() {
    let (_fixture, path, request) = case("candidate-faults", b"old bytes", b"new bytes", 2);

    for (faults, expected) in [
        (
            faults!(candidate_create: Some(Errno::NOSPC)),
            Outcome::StageFailed,
        ),
        (
            faults!(candidate_create: Some(Errno::PERM)),
            Outcome::PermissionDenied,
        ),
        (
            faults!(candidate_create: Some(Errno::INVAL)),
            Outcome::Unsupported,
        ),
        (faults!(candidate_write: true), Outcome::StageFailed),
        (
            faults!(candidate_fsync_first: Some(Errno::IO)),
            Outcome::StageFailed,
        ),
        (
            faults!(candidate_fchown: Some(Errno::PERM)),
            Outcome::PermissionDenied,
        ),
        (
            faults!(candidate_fchown: Some(Errno::NOSYS)),
            Outcome::Unsupported,
        ),
        (
            faults!(candidate_fchown: Some(Errno::IO)),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(candidate_fchmod: Some(Errno::PERM)),
            Outcome::PermissionDenied,
        ),
        (
            faults!(candidate_fchmod: Some(Errno::IO)),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(candidate_fsync_second: Some(Errno::NOSPC)),
            Outcome::StageFailed,
        ),
        (
            faults!(candidate_xattr: Some(XattrQuery::Names(b"user.x\0".to_vec()))),
            Outcome::UnsafeMetadata,
        ),
        (
            faults!(candidate_xattr: Some(XattrQuery::Error(Errno::NOSYS))),
            Outcome::Unsupported,
        ),
        (
            faults!(candidate_xattr: Some(XattrQuery::Error(Errno::IO))),
            Outcome::Failed,
        ),
    ] {
        let mut faults = faults;
        assert_eq!(run_faults(&request, &mut faults), expected);
        assert_clean_target(&path, b"old bytes");
    }
}

#[test]
fn pre_publish_fsync_failure_and_cancel_at_each_point() {
    let (_fixture, path, request) = case("pre-cancel", b"old", b"new", 2);

    let mut faults = faults!(pre_publish_fsync: Some(Errno::IO));
    assert_eq!(run_faults(&request, &mut faults), Outcome::StageFailed);
    assert_clean_target(&path, b"old");

    for point in [
        HookPoint::Entry,
        HookPoint::AfterParentOpen,
        HookPoint::AfterParentValidated,
        HookPoint::AfterTargetRead,
        HookPoint::AfterOldCopyReady,
        HookPoint::AfterCandidateReady,
        HookPoint::BeforeReverify,
        HookPoint::AfterReverify,
        HookPoint::BeforePrePublishFsync,
        HookPoint::AfterPrePublishFsync,
        HookPoint::BeforeRename,
    ] {
        let cancel = CancelFlag::new();
        let hook_cancel = cancel.clone();
        let mut hook = |seen: HookPoint| {
            if seen == point {
                hook_cancel.cancel();
            }
        };
        let mut faults = TestFaults::default();
        let outcome = run_with(&request, &cancel, &mut faults, &mut hook);
        assert_eq!(outcome, Outcome::Cancelled, "cancel at {point:?}");
        assert_clean_target(&path, b"old");
    }
}

#[test]
fn reverify_external_changes_fail_closed_with_cleanup() {
    let (fixture, path, request) = case("reverify-changes", b"old", b"new", 2);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::write(&path, b"external").expect("external edit");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::Changed);
    assert_eq!(fs::read(&path).expect("external"), b"external");
    assert_eq!(names(&fixture.root), vec!["note.md".to_owned()]);

    let (fixture, path, request) = case("reverify-missing", b"old", b"new", 2);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::remove_file(&path).expect("remove target");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::Missing);
    assert!(names(&fixture.root).is_empty());

    let fixture = Fixture::new("reverify-symlink");
    let path = fixture.path();
    let victim = fixture.root.join("victim.bin");
    fs::write(&victim, b"victim").expect("victim");
    let request = request_for(&path, b"old", b"new", 2);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::remove_file(&path).expect("remove target");
            symlink(&victim, &path).expect("symlink target");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::UnsafePath);
    assert_eq!(fs::read(&victim).expect("victim"), b"victim");
    assert!(old_copy_names(&fixture.root).is_empty());
    assert!(new_copy_names(&fixture.root).is_empty());

    let fixture = Fixture::new("reverify-hardlink");
    let path = fixture.path();
    let extra = fixture.root.join("extra.bin");
    let request = request_for(&path, b"old", b"new", 2);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::hard_link(&path, &extra).expect("add hardlink");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::Unsafe);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert!(old_copy_names(&fixture.root).is_empty());
    assert!(new_copy_names(&fixture.root).is_empty());

    let fixture = Fixture::new("reverify-parent-swap");
    let base = fixture.root.join("base");
    fs::create_dir(&base).expect("base");
    let path = base.join("note.md");
    let request = request_for(&path, b"old", b"new", 2);
    let moved = fixture.root.join("base-old");
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::rename(&base, &moved).expect("move parent");
            fs::create_dir(&base).expect("new parent");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::Changed);
    assert_eq!(fs::read(moved.join("note.md")).expect("old target"), b"old");
    assert_eq!(names(&moved), vec!["note.md".to_owned()]);
    assert!(names(&base).is_empty());
}

#[test]
fn rename_failure_three_way_recheck() {
    let (_fixture, path, request) = case("rename-not-published", b"old", b"new", 2);
    for (error, expected) in [
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::XDEV, Outcome::Unsupported),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::NOSPC, Outcome::StageFailed),
        (Errno::DQUOT, Outcome::StageFailed),
        (Errno::IO, Outcome::StageFailed),
    ] {
        let mut faults = faults!(rename_fault: Some(RenameFault::Unapplied(error)));
        assert_eq!(run_faults(&request, &mut faults), expected, "{error:?}");
        assert_clean_target(&path, b"old");
    }

    let (_fixture, path, request) = case("rename-applied", b"old", b"new", 2);
    let mut faults = faults!(rename_fault: Some(RenameFault::Applied(Errno::IO)));
    let outcome = run_faults(&request, &mut faults);
    assert!(matches!(outcome, Outcome::Replaced { .. }));
    assert_clean_target(&path, b"new");

    let (fixture, path, request) = case("rename-unknown", b"old", b"new", 2);
    let mut faults = faults!(rename_fault: Some(RenameFault::RemovedTarget(Errno::IO)));
    assert_eq!(run_faults(&request, &mut faults), Outcome::Unknown);
    assert!(!path.exists());
    let old = old_copy_names(&fixture.root);
    let new = new_copy_names(&fixture.root);
    assert_eq!(old.len(), 1);
    assert_eq!(new.len(), 1);
    assert_eq!(fs::read(fixture.root.join(&old[0])).expect("old"), b"old");
    assert_eq!(fs::read(fixture.root.join(&new[0])).expect("new"), b"new");
}

#[test]
fn post_publish_failures_are_unknown_and_preserve_old_copy() {
    let (fixture, path, request) = case("post-fsync", b"old", b"new", 2);
    let mut faults = faults!(post_publish_fsync: Some(Errno::IO));
    assert_eq!(run_faults(&request, &mut faults), Outcome::Unknown);
    assert_post_unknown(&fixture.root, &path, b"old", b"new");

    for mut faults in [
        faults!(post_reopen_parent: Some(Errno::NOENT)),
        faults!(post_stat: Some(Errno::IO)),
        faults!(post_open: Some(Errno::PERM)),
        faults!(post_fstat: Some(Errno::IO)),
        faults!(post_fd_xattr: Some(XattrQuery::Names(b"user.x\0".to_vec()))),
        faults!(post_path_xattr: Some(XattrQuery::Error(Errno::NOSYS))),
        faults!(post_read: true),
    ] {
        let (fixture, path, request) = case("post-faults", b"old", b"new", 2);
        assert_eq!(run_faults(&request, &mut faults), Outcome::Unknown);
        assert_post_unknown(&fixture.root, &path, b"old", b"new");
    }

    for point in [
        HookPoint::AfterRename,
        HookPoint::AfterPostPublishFsync,
        HookPoint::AfterReopenParent,
        HookPoint::AfterPostTargetOpen,
        HookPoint::AfterPostTargetRead,
        HookPoint::BeforeOldCopyUnlink,
    ] {
        let (fixture, path, request) = case("post-cancel", b"old", b"new", 2);
        let cancel = CancelFlag::new();
        let hook_cancel = cancel.clone();
        let mut hook = |seen: HookPoint| {
            if seen == point {
                hook_cancel.cancel();
            }
        };
        let mut faults = TestFaults::default();
        let outcome = run_with(&request, &cancel, &mut faults, &mut hook);
        assert_eq!(outcome, Outcome::Unknown, "post cancel at {point:?}");
        assert_post_unknown(&fixture.root, &path, b"old", b"new");
    }

    let (fixture, path, request) = case("post-mutate", b"old", b"new", 2);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterPostTargetRead {
            fs::write(&path, b"tampered").expect("tamper target");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::Unknown);
    assert_eq!(fs::read(&path).expect("tampered target"), b"tampered");
    assert_eq!(old_copy_names(&fixture.root).len(), 1);
}

fn assert_post_unknown(root: &Path, path: &Path, old: &[u8], new: &[u8]) {
    assert_eq!(fs::read(path).expect("new target"), new);
    let old_names = old_copy_names(root);
    assert_eq!(
        old_names.len(),
        1,
        "old copy must remain: {:?}",
        names(root)
    );
    assert_eq!(fs::read(root.join(&old_names[0])).expect("old copy"), old);
    let old_meta = fs::symlink_metadata(root.join(&old_names[0])).expect("old meta");
    assert_eq!(old_meta.mode() & 0o7777, 0o600, "old copy stays 0600");
    assert!(new_copy_names(root).is_empty(), "renamed temp is gone");
}

#[test]
fn panics_pre_and_post_publish_return_unknown() {
    for point in [
        HookPoint::Entry,
        HookPoint::AfterCandidateReady,
        HookPoint::BeforeRename,
    ] {
        let (_fixture, path, request) = case("pre-panic", b"old", b"new", 2);
        let mut hook = |seen: HookPoint| {
            if seen == point {
                panic!("injected pre-publish panic");
            }
        };
        let outcome = run_hook(&request, &mut hook);
        assert_eq!(outcome, Outcome::Unknown);
        assert_clean_target(&path, b"old");
    }

    for point in [
        HookPoint::AfterRename,
        HookPoint::AfterPostPublishFsync,
        HookPoint::AfterReopenParent,
        HookPoint::AfterPostTargetOpen,
        HookPoint::AfterPostTargetRead,
        HookPoint::BeforeOldCopyUnlink,
    ] {
        let (fixture, path, request) = case("post-panic", b"old", b"new", 2);
        let mut hook = |seen: HookPoint| {
            if seen == point {
                panic!("injected post-publish panic");
            }
        };
        let outcome = run_hook(&request, &mut hook);
        assert_eq!(outcome, Outcome::Unknown, "panic at {point:?}");
        assert_post_unknown(&fixture.root, &path, b"old", b"new");
    }
}

#[test]
fn old_copy_unlink_failure_keeps_replaced_and_cleanup_checks_dev_ino() {
    let (fixture, path, request) = case("unlink-fail", b"old", b"new", 2);
    let mut faults = faults!(fail_old_unlink: true);
    let outcome = run_faults(&request, &mut faults);
    assert!(matches!(outcome, Outcome::Replaced { .. }));
    assert_eq!(fs::read(&path).expect("target"), b"new");
    assert_eq!(old_copy_names(&fixture.root).len(), 1);

    let dir = fixture.root.join("cleanup");
    fs::create_dir(&dir).expect("cleanup dir");
    let victim = dir.join("victim");
    fs::write(&victim, b"keep").expect("victim");
    let parent_file = File::open(&dir).expect("parent file");
    let parent_fd: std::os::fd::OwnedFd = parent_file.into();
    let file = File::open(&victim).expect("victim file");
    let stat = fstat(&file).expect("stat");
    assert!(!temp::remove_verified(
        &parent_fd,
        "victim",
        &file,
        stat.st_dev,
        stat.st_ino + 1
    ));
    assert!(victim.exists());
    assert!(!temp::remove_verified(
        &parent_fd,
        "victim",
        &file,
        stat.st_dev + 1,
        stat.st_ino
    ));
    assert!(victim.exists());
    assert!(temp::remove_verified(
        &parent_fd,
        "victim",
        &file,
        stat.st_dev,
        stat.st_ino
    ));
    assert!(!victim.exists());

    let replaced = dir.join("replaced");
    fs::write(&replaced, b"old inode").expect("replaced");
    let old_file = File::open(&replaced).expect("old file");
    let old_stat = fstat(&old_file).expect("old stat");
    fs::remove_file(&replaced).expect("remove old");
    fs::write(&replaced, b"new inode").expect("new file");
    assert!(!temp::remove_verified(
        &parent_fd,
        "replaced",
        &old_file,
        old_stat.st_dev,
        old_stat.st_ino
    ));
    assert_eq!(fs::read(&replaced).expect("new inode stays"), b"new inode");
}

fn find_temp(root: &Path, prefix: &str) -> Option<PathBuf> {
    names(root)
        .into_iter()
        .find(|name| name.starts_with(prefix))
        .map(|name| root.join(name))
}

#[test]
fn cancel_after_old_copy_unlink_is_locked_to_replaced() {
    for (fail_old_unlink, fail_temp_cleanup, expect_old) in
        [(false, false, 0usize), (true, false, 1), (false, true, 1)]
    {
        let (fixture, path, request) = case("cancel-after-unlink", b"old", b"new", 2);
        let cancel = CancelFlag::new();
        let mut faults = faults!(
            fail_old_unlink: fail_old_unlink,
            fail_temp_cleanup: fail_temp_cleanup,
            cancel_after_old_unlink: Some(cancel.clone())
        );
        let mut hook = |_: HookPoint| {};
        let outcome = run_with(&request, &cancel, &mut faults, &mut hook);
        assert!(matches!(outcome, Outcome::Replaced { .. }));
        assert!(cancel.is_cancelled());
        assert_eq!(fs::read(&path).expect("target"), b"new");
        assert_eq!(old_copy_names(&fixture.root).len(), expect_old);
        assert!(new_copy_names(&fixture.root).is_empty());
        if expect_old == 1 {
            let name = &old_copy_names(&fixture.root)[0];
            assert_eq!(fs::read(fixture.root.join(name)).expect("old"), b"old");
        } else {
            assert_eq!(names(&fixture.root), vec!["note.md".to_owned()]);
        }
    }
}

#[test]
fn create_temp_initial_fstat_failure_preserves_owned_temp_residual() {
    let (_f_old, path, request) = case("old-initial-fstat", b"old", b"new", 2);
    let mut faults = faults!(old_initial_fstat: Some(Errno::IO));
    assert_eq!(run_faults(&request, &mut faults), Outcome::RecoveryFailed);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_eq!(old_copy_names(_f_old.root.as_path()).len(), 1);
    assert!(new_copy_names(&_f_old.root).is_empty());
    assert_eq!(names(&_f_old.root).len(), 2);

    let (_f_new, path, request) = case("new-initial-fstat", b"old", b"new", 2);
    let mut faults = faults!(candidate_initial_fstat: Some(Errno::PERM));
    assert_eq!(run_faults(&request, &mut faults), Outcome::PermissionDenied);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert!(old_copy_names(&_f_new.root).is_empty());
    assert_eq!(new_copy_names(&_f_new.root).len(), 1);
    assert_eq!(names(&_f_new.root).len(), 2);
}

#[test]
fn pre_publish_cleanup_failure_keeps_residue_and_determinate_outcome() {
    let (fixture, path, request) = case("cleanup-residue", b"old", b"new", 2);
    let mut faults = faults!(fail_temp_cleanup: true);
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateReady {
            fs::write(&path, b"external").expect("external edit");
        }
    };
    let outcome = run_with(&request, &CancelFlag::new(), &mut faults, &mut hook);
    assert_eq!(outcome, Outcome::Changed);
    assert_eq!(fs::read(&path).expect("external"), b"external");
    assert_eq!(old_copy_names(&fixture.root).len(), 1);
    assert_eq!(new_copy_names(&fixture.root).len(), 1);
    assert_eq!(names(&fixture.root).len(), 3);
}

#[test]
fn candidate_post_hash_fstat_checks_nlink_and_full_signature() {
    let (fixture, path, request) = case("post-hash-nlink", b"old bytes", b"new bytes", 2);
    let root = fixture.root.clone();
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateHash {
            let temp = find_temp(&root, ".nko-replace-new-").expect("candidate temp");
            fs::hard_link(&temp, root.join("extra-link")).expect("add hardlink");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::StageFailed);
    assert_eq!(fs::read(&path).expect("target"), b"old bytes");
    assert!(old_copy_names(&root).is_empty());
    assert!(new_copy_names(&root).is_empty());
    assert_eq!(
        fs::read(root.join("extra-link")).expect("extra"),
        b"new bytes"
    );

    let (fixture, path, request) = case("post-hash-signature", b"old bytes", b"new bytes", 2);
    let root = fixture.root.clone();
    let new_bytes = b"new bytes".to_vec();
    let mut hook = |point: HookPoint| {
        if point == HookPoint::AfterCandidateHash {
            std::thread::sleep(Duration::from_millis(2));
            let temp = find_temp(&root, ".nko-replace-new-").expect("candidate temp");
            let mut file = fs::OpenOptions::new()
                .write(true)
                .open(temp)
                .expect("open candidate");
            file.write_all(&new_bytes).expect("rewrite same bytes");
        }
    };
    let outcome = run_hook(&request, &mut hook);
    assert_eq!(outcome, Outcome::StageFailed);
    assert_eq!(fs::read(&path).expect("target"), b"old bytes");
    assert!(old_copy_names(&root).is_empty());
    assert!(new_copy_names(&root).is_empty());
}
