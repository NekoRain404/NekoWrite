use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome as Outcome, ExistingFileCheckPort, ExistingFileCheckRequest,
};
use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
};
use rustix::io::Errno;

use super::LinuxExistingFilePort;
use super::inspect::{HashOutcome, HookPoint, check_with_open_hooks, read_bounded};
use super::mapping::{
    map_leaf_open_error, map_leaf_stat_error, map_parent_open_error, map_post_stat_error,
};
use crate::LinuxSelectedFilePort;
use crate::linux_file_open::raw_openat2;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let raw_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko-platform-unit/nko-existing-check");
        fs::create_dir_all(&raw_root).expect("unit root");
        let root = fs::canonicalize(&raw_root).expect("canonical unit root");
        let path = root.join(format!(
            "{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).expect("fixture dir");
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn target(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target")
}

fn create_baseline(path: &Path, bytes: &[u8], attempt: u64) -> CreatedFileBaseline {
    let request =
        SelectedFileWriteRequest::new(target(path), bytes.to_vec(), attempt).expect("req");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    creation.created_baseline().expect("baseline").clone()
}

fn check_request(
    path: &Path,
    baseline: &CreatedFileBaseline,
    attempt: u64,
) -> ExistingFileCheckRequest {
    ExistingFileCheckRequest::new(target(path), baseline.clone(), attempt).expect("check request")
}

#[test]
fn frozen_errno_mappings_match_the_card() {
    for (errno, expected) in [
        (Errno::NOENT, Outcome::ParentMissing),
        (Errno::NOTDIR, Outcome::ParentNotDirectory),
        (Errno::LOOP, Outcome::UnsafePath),
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::IO, Outcome::Unavailable),
        (Errno::MFILE, Outcome::Unavailable),
    ] {
        assert_eq!(map_parent_open_error(errno), expected, "parent {errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, Outcome::Missing),
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::IO, Outcome::Failed),
        (Errno::MFILE, Outcome::Failed),
    ] {
        assert_eq!(map_leaf_stat_error(errno), expected, "stat {errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, Outcome::Missing),
        (Errno::LOOP, Outcome::UnsafePath),
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::IO, Outcome::Failed),
        (Errno::MFILE, Outcome::Failed),
    ] {
        assert_eq!(map_leaf_open_error(errno), expected, "open {errno:?}");
    }
    assert_eq!(map_post_stat_error(Errno::NOENT), Outcome::Changed);
    assert_eq!(map_post_stat_error(Errno::IO), Outcome::Failed);
}

#[test]
fn parent_open_seam_does_not_fallback_and_returns_mapped_outcome() {
    let fixture = Fixture::new("parent-seam");
    let path = fixture.0.join("note.md");
    let baseline = create_baseline(&path, b"x", 1);
    let request = check_request(&path, &baseline, 2);
    let cancel = CancelFlag::new();
    let mut calls = 0;
    let outcome = check_with_open_hooks(
        &request,
        &cancel,
        |_| {
            calls += 1;
            Err(Errno::NOSYS)
        },
        |_| {},
    );
    assert_eq!(outcome, Outcome::Unsupported);
    assert_eq!(calls, 1);
    assert_eq!(fs::read(&path).expect("file"), b"x");
}

#[test]
fn hooks_detect_races_and_cancellation_boundaries() {
    let fixture = Fixture::new("hooks");
    let base = fixture.0.join("base");
    fs::create_dir(&base).expect("base");
    let path = base.join("note.md");
    let victim = fixture.0.join("victim.bin");
    fs::write(&victim, b"victim").expect("victim");

    let baseline = create_baseline(&path, b"baseline", 1);
    let request = check_request(&path, &baseline, 2);
    let cancel = CancelFlag::new();
    let outcome = check_with_open_hooks(&request, &cancel, raw_openat2, |point| {
        if point == HookPoint::AfterStat {
            fs::remove_file(&path).expect("remove");
            symlink(&victim, &path).expect("symlink");
        }
    });
    assert_eq!(outcome, Outcome::UnsafePath);
    assert_eq!(fs::read(&victim).expect("victim bytes"), b"victim");
    fs::remove_file(&path).expect("remove link");
    assert_eq!(
        LinuxExistingFilePort::new().check_existing(
            &check_request(
                &fixture.0.join("missing-parent").join("note.md"),
                &baseline,
                3
            ),
            &CancelFlag::new()
        ),
        Outcome::ParentMissing
    );

    let baseline = create_baseline(&path, &vec![b'a'; 9000], 4);
    let request = check_request(&path, &baseline, 5);
    let cancel = CancelFlag::new();
    let mutated = std::cell::Cell::new(false);
    let outcome = check_with_open_hooks(&request, &cancel, raw_openat2, |point| {
        if point == HookPoint::DuringRead && !mutated.replace(true) {
            fs::write(&path, vec![b'b'; 9000]).expect("mutate during read");
        }
    });
    assert_eq!(outcome, Outcome::Changed);
    assert!(mutated.get());

    for point in [
        HookPoint::AfterParentOpen,
        HookPoint::AfterStat,
        HookPoint::AfterOpen,
        HookPoint::DuringRead,
        HookPoint::BeforePostFstat,
        HookPoint::BeforePostStat,
        HookPoint::AfterPostStat,
    ] {
        let fixture = Fixture::new("cancel-hooks");
        let path = fixture.0.join("note.md");
        let baseline = create_baseline(&path, b"cancel", 6);
        let request = check_request(&path, &baseline, 7);
        let cancel = CancelFlag::new();
        let hook_cancel = cancel.clone();
        let outcome = check_with_open_hooks(&request, &cancel, raw_openat2, |seen| {
            if seen == point {
                hook_cancel.cancel();
            }
        });
        assert_eq!(outcome, Outcome::Cancelled, "cancel at {point:?}");
    }
}

#[test]
fn post_open_inode_replacement_and_post_stat_symlink_are_classified() {
    let fixture = Fixture::new("post-open");
    let base = fixture.0.join("base");
    fs::create_dir(&base).expect("base");
    let path = base.join("note.md");
    let replacement = base.join("replacement.md");
    let old_name = base.join("old.md");
    fs::write(&replacement, b"baseline").expect("replacement");
    let baseline = create_baseline(&path, b"baseline", 1);
    let request = check_request(&path, &baseline, 2);
    let mut replaced = false;
    let outcome = check_with_open_hooks(&request, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::AfterOpen && !replaced {
            fs::rename(&path, &old_name).expect("move old inode aside");
            fs::rename(&replacement, &path).expect("replace path inode");
            replaced = true;
        }
    });
    assert_eq!(outcome, Outcome::Changed);

    let fixture = Fixture::new("post-stat-symlink");
    let path = fixture.0.join("note.md");
    let victim = fixture.0.join("victim.bin");
    fs::write(&victim, b"victim").expect("victim");
    let baseline = create_baseline(&path, b"baseline", 3);
    let request = check_request(&path, &baseline, 4);
    let mut linked = false;
    let outcome = check_with_open_hooks(&request, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostStat && !linked {
            fs::remove_file(&path).expect("remove");
            symlink(&victim, &path).expect("symlink");
            linked = true;
        }
    });
    assert_eq!(outcome, Outcome::Unsafe);

    let fixture = Fixture::new("post-stat-missing");
    let path = fixture.0.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 5);
    let request = check_request(&path, &baseline, 6);
    let mut removed = false;
    let outcome = check_with_open_hooks(&request, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostStat && !removed {
            fs::remove_file(&path).expect("remove before post stat");
            removed = true;
        }
    });
    assert_eq!(outcome, Outcome::Changed, "post-stat ENOENT is Changed");

    let fixture = Fixture::new("post-read-nlink");
    let path = fixture.0.join("note.md");
    let link = fixture.0.join("hardlink.md");
    let baseline = create_baseline(&path, b"baseline", 7);
    let request = check_request(&path, &baseline, 8);
    let mut linked = false;
    let outcome = check_with_open_hooks(&request, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostFstat && !linked {
            fs::hard_link(&path, &link).expect("add hardlink after read");
            linked = true;
        }
    });
    assert_eq!(
        outcome,
        Outcome::Changed,
        "post-read nlink change is Changed"
    );

    let fixture = Fixture::new("post-read-signature");
    let path = fixture.0.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 9);
    let request = check_request(&path, &baseline, 10);
    let mut changed = false;
    let outcome = check_with_open_hooks(&request, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostFstat && !changed {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))
                .expect("change mode after read");
            changed = true;
        }
    });
    assert_eq!(
        outcome,
        Outcome::Changed,
        "post-read metadata signature change is Changed"
    );
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("scripted read failure"))
    }
}

#[test]
fn bounded_hash_reports_read_failure_oversize_and_cancel() {
    let cancel = CancelFlag::new();
    let mut reader = FailingReader;
    assert!(matches!(
        read_bounded(&mut reader, &cancel, || {}),
        HashOutcome::Failed
    ));

    let mut infinite = io::repeat(0x5a);
    assert!(matches!(
        read_bounded(&mut infinite, &cancel, || {}),
        HashOutcome::TooLarge
    ));

    let cancelled = CancelFlag::new();
    cancelled.cancel();
    let mut reader = io::Cursor::new(b"bytes".to_vec());
    assert!(matches!(
        read_bounded(&mut reader, &cancelled, || {}),
        HashOutcome::Cancelled
    ));
}
