//! Real-disk acceptance tests for the Linux guarded replacement port. Every
//! fixture is exclusive under the project target directory (XFS on CI/dev).
//! Reads/writes may update atime and replacement changes inode/mtime/ctime;
//! neither is asserted as preserved.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome as Outcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
    MAX_EXISTING_FILE_REPLACE_BYTES,
};
use nekooffice_platform::{
    LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
};
use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
};
use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
};
use nekooffice_storage::{Fingerprint, TargetIdentity};
use rustix::fs::{CWD, FileType, Mode, XattrFlags, makedev, mkfifoat, mknodat, setxattr};
use rustix::process::{geteuid, umask};
use sha2::{Digest, Sha256};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("nko-existing-replace")
            .join(format!(
                "{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock")
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&base).expect("fixture root");
        Self { root: base }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn dir(&self, name: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir(&path).expect("fixture dir");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn target_for(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target")
}

fn create_with_baseline(path: &Path, bytes: &[u8], attempt: u64) -> CreatedFileBaseline {
    let request = SelectedFileWriteRequest::new(target_for(path), bytes.to_vec(), attempt)
        .expect("write req");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    creation
        .created_baseline()
        .expect("baseline created")
        .clone()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Recompute the exact baseline the old read port compares against for a
/// real on-disk file, so mode-specific fixtures (0640 etc.) can be tested.
fn baseline_from_disk(path: &Path) -> CreatedFileBaseline {
    let meta = fs::symlink_metadata(path).expect("metadata");
    let bytes = fs::read(path).expect("bytes");
    let digest = Sha256::digest(&bytes);
    let identity = TargetIdentity(format!(
        "linux:{}:{}:{}:{}:{}.{:09}:{}.{:09}",
        meta.dev(),
        meta.ino(),
        meta.mode(),
        meta.size(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec()
    ));
    CreatedFileBaseline::new(identity, Fingerprint(hex(digest.as_slice()))).expect("baseline")
}

fn build_request(
    path: &Path,
    baseline: CreatedFileBaseline,
    bytes: &[u8],
    attempt: u64,
) -> ExistingFileReplaceRequest {
    ExistingFileReplaceRequest::new(target_for(path), baseline, bytes.to_vec(), attempt)
        .expect("replace request")
}

fn replace_request(request: &ExistingFileReplaceRequest) -> Outcome {
    LinuxExistingFileReplacePort::new().replace_existing(request, &CancelFlag::new())
}

fn replace(path: &Path, baseline: CreatedFileBaseline, bytes: &[u8], attempt: u64) -> Outcome {
    let request = build_request(path, baseline, bytes, attempt);
    replace_request(&request)
}

fn fresh_request(path: &Path, old: &[u8], new: &[u8], attempt: u64) -> ExistingFileReplaceRequest {
    let baseline = create_with_baseline(path, old, 1);
    build_request(path, baseline, new, attempt)
}

fn entries(dir: &Path) -> Vec<String> {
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

fn assert_no_temps(dir: &Path, expected_names: &[&str]) {
    let mut expected = expected_names
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(entries(dir), expected);
}

fn check_existing(
    path: &Path,
    baseline: &CreatedFileBaseline,
    attempt: u64,
) -> ExistingFileCheckOutcome {
    let request = ExistingFileCheckRequest::new(target_for(path), baseline.clone(), attempt)
        .expect("check request");
    LinuxExistingFilePort::new().check_existing(&request, &CancelFlag::new())
}

struct UmaskGuard(Mode);

impl Drop for UmaskGuard {
    fn drop(&mut self) {
        let _ = umask(self.0);
    }
}

fn with_umask(mask: u32) -> UmaskGuard {
    UmaskGuard(umask(Mode::from_raw_mode(mask)))
}

#[test]
fn replaces_real_file_changes_inode_preserves_metadata_and_confirms_baseline() {
    let _lock = serial();
    let fixture = Fixture::new("success");
    let path = fixture.path("note.md");
    let old = b"old bytes\n".to_vec();
    let new = b"new bytes with more content\n".to_vec();
    let baseline = create_with_baseline(&path, &old, 1);
    let before = fs::symlink_metadata(&path).expect("before");
    let old_check = check_existing(&path, &baseline, 2);
    assert_eq!(old_check, ExistingFileCheckOutcome::MatchesBaseline);

    let outcome = replace(&path, baseline.clone(), &new, 2);
    let new_baseline = match outcome {
        Outcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced, got {other:?}"),
    };
    let after = fs::symlink_metadata(&path).expect("after");
    assert_eq!(fs::read(&path).expect("bytes"), new);
    assert_ne!(before.ino(), after.ino(), "replacement uses a new inode");
    assert_eq!(before.uid(), after.uid());
    assert_eq!(before.gid(), after.gid());
    assert_eq!(before.mode() & 0o7777, after.mode() & 0o7777);
    assert_eq!(after.nlink(), 1);
    assert_no_temps(&fixture.root, &["note.md"]);

    assert_eq!(
        check_existing(&path, &baseline, 3),
        ExistingFileCheckOutcome::Changed
    );
    assert_eq!(
        check_existing(&path, &new_baseline, 4),
        ExistingFileCheckOutcome::MatchesBaseline
    );
}

#[test]
fn consecutive_replacements_advance_the_baseline_each_time() {
    let _lock = serial();
    let fixture = Fixture::new("consecutive");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"v0", 1);
    let mut previous_inode = fs::symlink_metadata(&path).expect("v0").ino();
    let mut current = baseline;
    for (index, bytes) in [b"v1".as_slice(), b"v2", b"v3"].into_iter().enumerate() {
        let attempt = index as u64 + 2;
        let next = match replace(&path, current.clone(), bytes, attempt) {
            Outcome::Replaced { baseline } => baseline,
            other => panic!("expected Replaced at {attempt}, got {other:?}"),
        };
        assert_eq!(fs::read(&path).expect("bytes"), bytes);
        let inode = fs::symlink_metadata(&path).expect("meta").ino();
        assert_ne!(inode, previous_inode);
        previous_inode = inode;
        assert_eq!(
            check_existing(&path, &current, attempt + 10),
            ExistingFileCheckOutcome::Changed
        );
        assert_eq!(
            check_existing(&path, &next, attempt + 20),
            ExistingFileCheckOutcome::MatchesBaseline
        );
        assert_no_temps(&fixture.root, &["note.md"]);
        current = next;
    }
}

#[test]
fn empty_file_eight_mib_boundary_and_back_to_empty() {
    let _lock = serial();
    let fixture = Fixture::new("boundaries");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"", 1);
    let big = vec![b'a'; MAX_EXISTING_FILE_REPLACE_BYTES];
    let baseline = match replace(&path, baseline, &big, 2) {
        Outcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced for 8 MiB, got {other:?}"),
    };
    assert_eq!(
        fs::symlink_metadata(&path).expect("meta").size(),
        MAX_EXISTING_FILE_REPLACE_BYTES as u64
    );
    assert_eq!(fs::read(&path).expect("bytes"), big);
    assert_no_temps(&fixture.root, &["note.md"]);

    let baseline_empty = match replace(&path, baseline, b"", 3) {
        Outcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced for empty target, got {other:?}"),
    };
    assert_eq!(fs::read(&path).expect("bytes"), b"");
    assert_eq!(
        check_existing(&path, &baseline_empty, 4),
        ExistingFileCheckOutcome::MatchesBaseline
    );
    assert_no_temps(&fixture.root, &["note.md"]);

    // 8 MiB old file copied into the old-copy temp path.
    let baseline_big = match replace(&path, baseline_empty, &big, 5) {
        Outcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced for 8 MiB old target, got {other:?}"),
    };
    let baseline_small = match replace(&path, baseline_big, b"small", 6) {
        Outcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced from 8 MiB old target, got {other:?}"),
    };
    assert_eq!(
        check_existing(&path, &baseline_small, 7),
        ExistingFileCheckOutcome::MatchesBaseline
    );
}

#[test]
fn preserves_0640_mode_under_various_umasks() {
    let _lock = serial();
    for mask in [0o200u32, 0o100, 0o077] {
        let fixture = Fixture::new("umask");
        let path = fixture.path("note.md");
        fs::write(&path, b"old").expect("write");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("chmod 0640");
        let baseline = baseline_from_disk(&path);
        let _umask = with_umask(mask);
        let outcome = replace(&path, baseline, b"new", 2);
        assert!(
            matches!(outcome, Outcome::Replaced { .. }),
            "umask {mask:o}: {outcome:?}"
        );
        let meta = fs::symlink_metadata(&path).expect("meta");
        assert_eq!(
            meta.mode() & 0o7777,
            0o640,
            "umask {mask:o} must not weaken mode"
        );
        assert_eq!(fs::read(&path).expect("bytes"), b"new");
        assert_eq!(meta.nlink(), 1);
        assert_no_temps(&fixture.root, &["note.md"]);
    }
}

#[test]
fn external_modifications_are_refused_without_writing() {
    let _lock = serial();

    let fixture = Fixture::new("content-changed");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::write(&path, b"different").expect("modify content");
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(fs::read(&path).expect("target"), b"different");
    assert_no_temps(&fixture.root, &["note.md"]);

    let fixture = Fixture::new("same-content-new-inode");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"same", b"new", 2);
    let mode = fs::symlink_metadata(&path).expect("meta").mode() & 0o7777;
    let replacement = fixture.path("replacement.tmp");
    fs::write(&replacement, b"same").expect("replacement");
    fs::set_permissions(&replacement, fs::Permissions::from_mode(mode)).expect("mode");
    fs::rename(&replacement, &path).expect("swap inode");
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(fs::read(&path).expect("target"), b"same");
    assert_no_temps(&fixture.root, &["note.md"]);

    let fixture = Fixture::new("mtime-ctime-changed");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"same bytes", b"new", 2);
    std::thread::sleep(Duration::from_millis(2));
    let mut file = OpenOptions::new().write(true).open(&path).expect("open");
    file.write_all(b"same bytes").expect("rewrite same bytes");
    drop(file);
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(fs::read(&path).expect("target"), b"same bytes");
    assert_no_temps(&fixture.root, &["note.md"]);

    let fixture = Fixture::new("chmod-changed");
    let path = fixture.path("note.md");
    fs::write(&path, b"old").expect("write");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("0640");
    let baseline = baseline_from_disk(&path);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("0600");
    let request = build_request(&path, baseline, b"new", 2);
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_no_temps(&fixture.root, &["note.md"]);

    let fixture = Fixture::new("group-writable");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o664)).expect("0664");
    assert_eq!(replace_request(&request), Outcome::Unsafe);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_no_temps(&fixture.root, &["note.md"]);

    let fixture = Fixture::new("target-oversize");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    let file = OpenOptions::new().write(true).open(&path).expect("open");
    file.set_len(MAX_EXISTING_FILE_REPLACE_BYTES as u64 + 1)
        .expect("oversize target");
    drop(file);
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(
        fs::symlink_metadata(&path).expect("meta").size(),
        MAX_EXISTING_FILE_REPLACE_BYTES as u64 + 1
    );
    assert_no_temps(&fixture.root, &["note.md"]);
}

#[test]
fn missing_target_and_parent_path_errors() {
    let _lock = serial();

    let fixture = Fixture::new("missing-target");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::remove_file(&path).expect("remove");
    assert_eq!(replace_request(&request), Outcome::Missing);
    assert!(entries(&fixture.root).is_empty());

    let fixture = Fixture::new("parent-missing");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::remove_dir_all(&base).expect("remove parent");
    assert_eq!(replace_request(&request), Outcome::ParentMissing);

    let fixture = Fixture::new("parent-not-dir");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::remove_dir_all(&base).expect("remove parent");
    fs::write(&base, b"not a directory").expect("file parent");
    assert_eq!(replace_request(&request), Outcome::ParentNotDirectory);

    let fixture = Fixture::new("ancestor-symlink");
    let real = fixture.dir("real");
    let real_path = real.join("note.md");
    let baseline = create_with_baseline(&real_path, b"old", 1);
    let link = fixture.path("link");
    symlink(&real, &link).expect("ancestor symlink");
    let resolved = link.join("note.md");
    let request = build_request(&resolved, baseline, b"new", 2);
    assert_eq!(replace_request(&request), Outcome::UnsafePath);
    assert_eq!(fs::read(&real_path).expect("target"), b"old");
    assert_no_temps(&real, &["note.md"]);
}

#[test]
fn unsafe_leaf_types_links_special_bits_and_owner() {
    let _lock = serial();

    let fixture = Fixture::new("leaf-symlink");
    let path = fixture.path("note.md");
    let victim = fixture.path("victim.bin");
    fs::write(&victim, b"victim").expect("victim");
    let baseline = create_with_baseline(&fixture.path("orig.md"), b"old", 1);
    symlink(&victim, &path).expect("leaf symlink");
    let request = build_request(&path, baseline, b"new", 2);
    assert_eq!(replace_request(&request), Outcome::UnsafePath);
    assert_eq!(fs::read(&victim).expect("victim"), b"victim");

    let fixture = Fixture::new("leaf-dir");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"old", 1);
    fs::remove_file(&path).expect("remove file");
    fs::create_dir(&path).expect("directory at leaf");
    let request = build_request(&path, baseline, b"new", 2);
    assert_eq!(replace_request(&request), Outcome::Unsafe);

    let fixture = Fixture::new("leaf-fifo");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"old", 1);
    fs::remove_file(&path).expect("remove file");
    mkfifoat(CWD, &path, Mode::RUSR | Mode::WUSR).expect("fifo");
    let request = build_request(&path, baseline, b"new", 2);
    assert_eq!(replace_request(&request), Outcome::Unsafe);

    let fixture = Fixture::new("leaf-device");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"old", 1);
    fs::remove_file(&path).expect("remove file");
    match mknodat(
        CWD,
        &path,
        FileType::CharacterDevice,
        Mode::RUSR | Mode::WUSR,
        makedev(1, 3),
    ) {
        Ok(()) => {
            let request = build_request(&path, baseline, b"new", 2);
            assert_eq!(replace_request(&request), Outcome::Unsafe);
        }
        Err(error) => eprintln!("blocked: device node fixture unavailable: {error:?}"),
    }

    let fixture = Fixture::new("leaf-hardlink");
    let path = fixture.path("note.md");
    let extra = fixture.path("extra.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::hard_link(&path, &extra).expect("hardlink");
    assert_eq!(replace_request(&request), Outcome::Unsafe);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_no_temps(&fixture.root, &["note.md", "extra.md"]);

    let fixture = Fixture::new("leaf-special");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o4644)).expect("setuid");
    assert_eq!(replace_request(&request), Outcome::Unsafe);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o1644)).expect("sticky");
    assert_eq!(replace_request(&request), Outcome::Unsafe);
    assert_eq!(fs::read(&path).expect("target"), b"old");

    let fixture = Fixture::new("leaf-owner");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    match chown(&path, Some(65534), None) {
        Ok(()) => assert_eq!(replace_request(&request), Outcome::Unsafe),
        Err(error) if geteuid().is_root() => panic!("root chown failed: {error}"),
        Err(error) => eprintln!("blocked: wrong-owner fixture needs root: {error}"),
    }
}

#[test]
fn unsafe_parent_modes_and_owner() {
    let _lock = serial();
    let fixture = Fixture::new("parent-mode");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    fs::set_permissions(&base, fs::Permissions::from_mode(0o775)).expect("group writable");
    assert_eq!(replace_request(&request), Outcome::UnsafeParent);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_no_temps(&base, &["note.md"]);
    fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).expect("restore");

    match chown(&base, Some(65534), None) {
        Ok(()) => assert_eq!(replace_request(&request), Outcome::UnsafeParent),
        Err(error) if geteuid().is_root() => panic!("root chown failed: {error}"),
        Err(error) => eprintln!("blocked: parent owner fixture needs root: {error}"),
    }
}

#[test]
fn xattr_target_acl_and_selinux_refusals_or_blocked() {
    let _lock = serial();

    let fixture = Fixture::new("target-user-xattr");
    let path = fixture.path("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    match setxattr(&path, "user.nko", b"1", XattrFlags::empty()) {
        Ok(()) => {
            assert_eq!(replace_request(&request), Outcome::UnsafeMetadata);
            assert_eq!(fs::read(&path).expect("target"), b"old");
            assert_no_temps(&fixture.root, &["note.md"]);
        }
        Err(error) => eprintln!("blocked: user xattr unsupported here: {error:?}"),
    }

    let fixture = Fixture::new("parent-default-acl");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let request = fresh_request(&path, b"old", b"new", 2);
    let mut acl = Vec::new();
    acl.extend_from_slice(&2u32.to_ne_bytes());
    for (tag, perm, id) in [
        (0x01u16, 0x07u16, u32::MAX),
        (0x04u16, 0x05u16, u32::MAX),
        (0x10u16, 0x05u16, u32::MAX),
        (0x20u16, 0x05u16, u32::MAX),
    ] {
        acl.extend_from_slice(&tag.to_ne_bytes());
        acl.extend_from_slice(&perm.to_ne_bytes());
        acl.extend_from_slice(&id.to_ne_bytes());
    }
    match setxattr(&base, "system.posix_acl_default", &acl, XattrFlags::empty()) {
        Ok(()) => {
            assert_eq!(replace_request(&request), Outcome::UnsafeParent);
            assert_eq!(fs::read(&path).expect("target"), b"old");
            assert_no_temps(&base, &["note.md"]);
        }
        Err(error) => eprintln!("blocked: default ACL fixture unavailable: {error:?}"),
    }

    eprintln!("blocked: SELinux label fixture is not constructible in this environment");
}

#[test]
fn cancellation_and_decoy_temps_are_never_touched() {
    let _lock = serial();
    let fixture = Fixture::new("cancel-decoy");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"old", 1);
    let decoy = fixture.path(".nko-replace-old-1-999-0");
    let decoy_new = fixture.path(".nko-replace-new-1-999-0");
    fs::write(&decoy, b"someone else's old").expect("decoy old");
    fs::write(&decoy_new, b"someone else's new").expect("decoy new");
    let cancel = CancelFlag::new();
    cancel.cancel();
    let request = build_request(&path, baseline.clone(), b"new", 2);
    let outcome = LinuxExistingFileReplacePort::new().replace_existing(&request, &cancel);
    assert_eq!(outcome, Outcome::Cancelled);
    assert_eq!(fs::read(&path).expect("target"), b"old");
    assert_eq!(fs::read(&decoy).expect("decoy old"), b"someone else's old");
    assert_eq!(
        fs::read(&decoy_new).expect("decoy new"),
        b"someone else's new"
    );

    // A pre-publish failure (external edit) must also only clean its own temps.
    fs::write(&path, b"external").expect("external edit");
    assert_eq!(replace_request(&request), Outcome::Changed);
    assert_eq!(fs::read(&decoy).expect("decoy old"), b"someone else's old");
    assert_eq!(
        fs::read(&decoy_new).expect("decoy new"),
        b"someone else's new"
    );
    assert_eq!(
        entries(&fixture.root),
        vec![
            ".nko-replace-new-1-999-0".to_owned(),
            ".nko-replace-old-1-999-0".to_owned(),
            "note.md".to_owned()
        ]
    );
}

#[test]
fn failed_cancelled_attempt_keeps_target_retryable_with_fresh_attempt() {
    let _lock = serial();
    let fixture = Fixture::new("retryable");
    let path = fixture.path("note.md");
    let baseline = create_with_baseline(&path, b"old", 1);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let first = build_request(&path, baseline.clone(), b"new", 2);
    assert_eq!(
        LinuxExistingFileReplacePort::new().replace_existing(&first, &cancel),
        Outcome::Cancelled
    );
    assert_eq!(fs::read(&path).expect("target"), b"old");
    let second = build_request(&path, baseline, b"new", 3);
    assert!(matches!(replace_request(&second), Outcome::Replaced { .. }));
    assert_eq!(fs::read(&path).expect("target"), b"new");
    assert_no_temps(&fixture.root, &["note.md"]);
}
