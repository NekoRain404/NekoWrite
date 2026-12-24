use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::selected_file::{CancelFlag, MAX_SELECTED_FILE_BYTES, SelectedFileTarget};
use nekooffice_storage::selected_file_read::{
    SelectedFileReadOutcome as Outcome, SelectedFileReadRequest,
};
use rustix::io::Errno;

use super::inspect::{BoundedRead, HookPoint, read_bounded, read_with_open_hooks};
use super::mapping::{
    map_leaf_open_error, map_leaf_stat_error, map_parent_open_error, map_post_stat_error,
};
use crate::linux_file_open::raw_openat2;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let raw_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko-platform-unit/nko-selected-read");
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

fn request(path: &Path) -> SelectedFileReadRequest {
    SelectedFileReadRequest::new(target(path), 9).expect("request")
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
    ] {
        assert_eq!(map_leaf_open_error(errno), expected, "open {errno:?}");
    }
    assert_eq!(map_post_stat_error(Errno::NOENT), Outcome::Changed);
    assert_eq!(map_post_stat_error(Errno::IO), Outcome::Failed);
}

#[test]
fn parent_open_seam_does_not_fallback() {
    let fixture = Fixture::new("parent-seam");
    let path = fixture.0.join("note.md");
    fs::write(&path, b"x").expect("write");
    let req = request(&path);
    let cancel = CancelFlag::new();
    let mut calls = 0;
    let outcome = read_with_open_hooks(
        &req,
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
    fs::write(&path, b"baseline").expect("baseline");
    let req = request(&path);
    let cancel = CancelFlag::new();

    let outcome = read_with_open_hooks(&req, &cancel, raw_openat2, |point| {
        if point == HookPoint::AfterStat {
            fs::remove_file(&path).expect("remove");
            symlink(&victim, &path).expect("symlink");
        }
    });
    assert_eq!(outcome, Outcome::UnsafePath);
    assert_eq!(fs::read(&victim).expect("victim"), b"victim");
    fs::remove_file(&path).expect("remove link");

    fs::write(&path, b"a".repeat(9000)).expect("rewrite");
    let mutated = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::DuringRead && !mutated.replace(true) {
            fs::write(&path, b"b".repeat(9000)).expect("mutate during read");
        }
    });
    assert_eq!(outcome, Outcome::Changed);
    assert!(mutated.get());

    fs::write(&path, b"a".repeat(9000)).expect("rewrite truncate");
    let truncated = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::DuringRead && !truncated.replace(true) {
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("open")
                .set_len(100)
                .expect("truncate");
        }
    });
    assert_eq!(outcome, Outcome::Changed);

    fs::write(&path, b"small").expect("rewrite growth");
    let grown = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::DuringRead && !grown.replace(true) {
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("open")
                .set_len((MAX_SELECTED_FILE_BYTES + 1) as u64)
                .expect("grow");
        }
    });
    assert_eq!(outcome, Outcome::Changed);

    let replacement = base.join("replacement.md");
    fs::write(&replacement, b"baseline").expect("replacement");
    fs::write(&path, b"baseline").expect("restore");
    let old_name = base.join("old.md");
    let replaced = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::AfterOpen && !replaced.replace(true) {
            fs::rename(&path, &old_name).expect("move old");
            fs::rename(&replacement, &path).expect("replace path");
        }
    });
    assert_eq!(outcome, Outcome::Changed);

    fs::write(&path, b"baseline").expect("restore post-symlink");
    let linked = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostStat && !linked.replace(true) {
            fs::remove_file(&path).expect("remove");
            symlink(&victim, &path).expect("symlink");
        }
    });
    assert_eq!(outcome, Outcome::Unsafe);
    fs::remove_file(&path).expect("remove link");

    fs::write(&path, b"baseline").expect("restore post-dir");
    let made_dir = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostStat && !made_dir.replace(true) {
            fs::remove_file(&path).expect("remove");
            fs::create_dir(&path).expect("directory");
        }
    });
    assert_eq!(outcome, Outcome::Unsafe);
    fs::remove_dir_all(&path).expect("remove dir");
    fs::write(&path, b"cancel").expect("restore cancel");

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
        fs::write(&path, b"cancel").expect("write");
        let req = request(&path);
        let cancel = CancelFlag::new();
        let hook_cancel = cancel.clone();
        let outcome = read_with_open_hooks(&req, &cancel, raw_openat2, |seen| {
            if seen == point {
                hook_cancel.cancel();
            }
        });
        assert_eq!(outcome, Outcome::Cancelled, "cancel at {point:?}");
    }
}

#[test]
fn post_read_path_removal_metadata_and_nlink_changes_are_changed() {
    let fixture = Fixture::new("post-stat-missing");
    let base = fixture.0.join("base");
    fs::create_dir(&base).expect("base");
    let path = base.join("note.md");
    fs::write(&path, b"baseline").expect("write");
    let req = request(&path);
    let removed = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostStat && !removed.replace(true) {
            fs::remove_file(&path).expect("remove before post stat");
        }
    });
    assert_eq!(
        outcome,
        Outcome::Changed,
        "post-stat removal must not be Read"
    );
    assert!(!path.exists());

    let fixture = Fixture::new("post-fstat-metadata");
    let path = fixture.0.join("note.md");
    fs::write(&path, b"baseline").expect("write");
    let req = request(&path);
    let before_mode = fs::metadata(&path).expect("meta").mode() & 0o777;
    let changed_mode = if before_mode == 0o644 { 0o600 } else { 0o644 };
    let changed = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostFstat && !changed.replace(true) {
            fs::set_permissions(&path, fs::Permissions::from_mode(changed_mode))
                .expect("change mode before post fstat");
        }
    });
    assert_eq!(
        outcome,
        Outcome::Changed,
        "post-fstat metadata change must not be Read"
    );
    assert_ne!(
        fs::metadata(&path).expect("meta").mode() & 0o777,
        before_mode
    );

    let fixture = Fixture::new("post-fstat-nlink");
    let base = fixture.0.join("base");
    fs::create_dir(&base).expect("base");
    let path = base.join("note.md");
    let link = base.join("hard.md");
    fs::write(&path, b"baseline").expect("write");
    let req = request(&path);
    let linked = std::cell::Cell::new(false);
    let outcome = read_with_open_hooks(&req, &CancelFlag::new(), raw_openat2, |point| {
        if point == HookPoint::BeforePostFstat && !linked.replace(true) {
            fs::hard_link(&path, &link).expect("add hardlink before post fstat");
        }
    });
    assert_eq!(
        outcome,
        Outcome::Changed,
        "post-fstat nlink change must not be Read"
    );
    assert_eq!(fs::metadata(&path).expect("meta").nlink(), 2);
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("scripted read failure"))
    }
}

#[test]
fn bounded_read_reports_failure_growth_and_cancel() {
    let cancel = CancelFlag::new();
    assert!(matches!(
        read_bounded(&mut FailingReader, 0, &cancel, || {}),
        BoundedRead::Failed
    ));

    let mut infinite = io::repeat(0x5a);
    assert!(matches!(
        read_bounded(&mut infinite, 0, &cancel, || {}),
        BoundedRead::Changed
    ));

    let cancelled = CancelFlag::new();
    cancelled.cancel();
    let mut reader = io::Cursor::new(b"bytes".to_vec());
    assert!(matches!(
        read_bounded(&mut reader, 0, &cancelled, || {}),
        BoundedRead::Cancelled
    ));
}
