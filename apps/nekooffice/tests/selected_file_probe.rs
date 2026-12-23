//! NKO-101/103 real Linux filesystem integration probe for the selected-file
//! create-only port. It drives the real `LinuxSelectedFilePort` exclusively
//! through the platform's frozen re-export surface (no storage/migration
//! direct dependency) and never parses note content.
//!
//! Exclusive fixtures live under the project target directory; no test touches
//! user data or real XDG directories. Unsupported `openat2`, post-publish
//! cancellation classification and outcome mapping are covered by the
//! platform's seam/fake-port unit tests; real ENOSPC/EIO and `O_TMPFILE`-less
//! filesystems are not constructible here and are recorded as blocked in the
//! slice report rather than faked.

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
use std::sync::{Arc, Barrier, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, MAX_SELECTED_FILE_BYTES, MAX_SELECTED_FILE_NAME_BYTES,
    SelectedFilePort, SelectedFileTarget, SelectedFileTargetError, SelectedFileWriteOutcome,
    SelectedFileWriteRequest, SelectedFileWriteRequestError,
};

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
                "nko101-real-selected-file-{label}-{}-{}-{}",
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

    fn dir(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir(&path).expect("create fixture dir");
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
        return PathBuf::from(path).join("nko101-real-selected-file");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko101-real-selected-file");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko101-real-selected-file")
}

fn port() -> LinuxSelectedFilePort {
    LinuxSelectedFilePort::new()
}

fn target_for(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("valid selected file target")
}

fn request_for(path: &Path, bytes: impl Into<Vec<u8>>, attempt: u64) -> SelectedFileWriteRequest {
    SelectedFileWriteRequest::new(target_for(path), bytes, attempt).expect("valid write request")
}

fn write(path: &Path, bytes: impl Into<Vec<u8>>, attempt: u64) -> SelectedFileWriteOutcome {
    let request = request_for(path, bytes, attempt);
    port().write_new_file(&request, &CancelFlag::new())
}

fn write_with_timeout(path: &Path, bytes: Vec<u8>, attempt: u64) -> SelectedFileWriteOutcome {
    let request = request_for(path, bytes, attempt);
    let (sender, receiver) = mpsc::channel();
    let _worker = thread::spawn(move || {
        let outcome = port().write_new_file(&request, &CancelFlag::new());
        let _ = sender.send(outcome);
    });
    receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("existing leaf must not block on open")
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

fn base_names(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir)
        .expect("read fixture dir")
        .map(|entry| {
            entry
                .expect("fixture entry")
                .file_name()
                .to_str()
                .expect("utf8 fixture name")
                .to_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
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

#[test]
fn port_is_stateless_default_send_sync_and_reexports_are_usable() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LinuxSelectedFilePort>();
    assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
    assert_eq!(MAX_SELECTED_FILE_NAME_BYTES, 255);
    let from_new = LinuxSelectedFilePort::new();
    let from_default: LinuxSelectedFilePort = Default::default();
    let fixture = Fixture::new("port");
    let base = fixture.dir("base");
    let path = base.join("stateless.md");
    let request = request_for(&path, b"stateless".to_vec(), 1);
    let cancel = CancelFlag::new();
    assert_eq!(
        from_new.write_new_file(&request, &cancel),
        SelectedFileWriteOutcome::Created
    );
    assert_eq!(
        from_default.write_new_file(
            &request_for(&base.join("second.md"), b"x".to_vec(), 2),
            &cancel
        ),
        SelectedFileWriteOutcome::Created
    );
    let boxed: Box<dyn SelectedFilePort> = Box::new(LinuxSelectedFilePort);
    assert_eq!(
        boxed.write_new_file(
            &request_for(&base.join("third.mdx"), b"y".to_vec(), 3),
            &cancel
        ),
        SelectedFileWriteOutcome::Created
    );
}

#[test]
fn creates_empty_file_exactly_and_preserves_sentinels() {
    let fixture = Fixture::new("empty");
    let base = fixture.dir("base");
    let sentinels = fixture.dir("sentinels");
    fs::write(sentinels.join("before.bin"), b"before\0\xff").expect("write sentinel");
    fs::write(sentinels.join("after.bin"), b"after\0\xfe").expect("write sentinel");
    let before = snapshot_tree(&sentinels);
    let path = base.join("empty.md");
    assert_eq!(
        write(&path, Vec::new(), 4),
        SelectedFileWriteOutcome::Created
    );
    assert_eq!(fs::read(&path).expect("read empty copy"), Vec::<u8>::new());
    assert_eq!(fs::metadata(&path).expect("metadata").len(), 0);
    assert_eq!(base_names(&base), vec!["empty.md"]);
    assert_eq!(snapshot_tree(&sentinels), before);
}

#[test]
fn creates_opaque_bytes_exactly_without_decoding() {
    let fixture = Fixture::new("opaque");
    let base = fixture.dir("base");
    let bytes = b"\0opaque note copy\xff\x7f\r\nline".to_vec();
    let path = base.join("opaque.MDX");
    assert_eq!(
        write(&path, bytes.clone(), 5),
        SelectedFileWriteOutcome::Created
    );
    assert_eq!(fs::read(&path).expect("read opaque copy"), bytes);
    assert_eq!(base_names(&base), vec!["opaque.MDX"]);
}

#[test]
fn creates_large_copy_exactly() {
    let fixture = Fixture::new("large");
    let base = fixture.dir("base");
    let path = base.join("large.md");
    let bytes = vec![0x5Au8; 1_048_576];
    assert_eq!(
        write(&path, bytes.clone(), 6),
        SelectedFileWriteOutcome::Created
    );
    let stored = fs::read(&path).expect("read large copy");
    assert_eq!(stored.len(), bytes.len());
    assert_eq!(stored, bytes);
}

#[test]
fn existing_regular_is_never_overwritten() {
    let fixture = Fixture::new("existing-regular");
    let base = fixture.dir("base");
    let path = base.join("existing.md");
    fs::write(&path, b"existing regular\0\xff").expect("write existing");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&path, b"replacement".to_vec(), 7),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(
        fs::read(&path).expect("existing bytes"),
        b"existing regular\0\xff"
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(base_names(&base), vec!["existing.md"]);
}

#[test]
fn existing_directory_is_never_overwritten() {
    let fixture = Fixture::new("existing-dir");
    let base = fixture.dir("base");
    let path = base.join("directory.md");
    fs::create_dir(&path).expect("create directory leaf");
    fs::write(path.join("inside.bin"), b"inside").expect("write inside");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&path, b"replacement".to_vec(), 8),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn existing_symlink_is_not_followed_or_overwritten() {
    let fixture = Fixture::new("existing-symlink");
    let base = fixture.dir("base");
    let outside = fixture.path("outside.bin");
    fs::write(&outside, b"symlink target").expect("write outside");
    let link = base.join("link.md");
    symlink(&outside, &link).expect("create symlink leaf");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&link, b"replacement".to_vec(), 9),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(
        fs::read(&outside).expect("outside bytes"),
        b"symlink target"
    );
    fs::remove_file(&link).expect("remove link");

    let dangling = base.join("dangling.mdx");
    let missing_target = fixture.path("must-not-be-created.txt");
    symlink(&missing_target, &dangling).expect("dangling symlink leaf");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&dangling, b"replacement".to_vec(), 10),
        SelectedFileWriteOutcome::TargetExists
    );
    assert!(
        !missing_target.exists(),
        "dangling symlink must not be followed"
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn existing_fifo_is_not_blocked_or_overwritten() {
    let fixture = Fixture::new("existing-fifo");
    let base = fixture.dir("base");
    let path = base.join("pipe.md");
    if !try_mkfifo(&path) {
        return;
    }
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write_with_timeout(&path, b"replacement".to_vec(), 11),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn existing_socket_is_not_overwritten() {
    let fixture = Fixture::new("existing-socket");
    let base = fixture.dir("base");
    let Some(_listener) = bind_unix_socket(&base, "socket.md") else {
        return;
    };
    let path = base.join("socket.md");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write_with_timeout(&path, b"replacement".to_vec(), 12),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn parent_missing_does_not_create_parents_or_file() {
    let fixture = Fixture::new("missing-parent");
    let missing_parent = fixture.path("missing");
    let path = missing_parent.join("copy.md");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&path, b"x".to_vec(), 13),
        SelectedFileWriteOutcome::ParentMissing
    );
    assert!(!missing_parent.exists());
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn parent_not_directory_and_symlinked_parents_are_rejected() {
    let fixture = Fixture::new("parent-refusals");
    let file_parent = fixture.path("file-parent");
    fs::write(&file_parent, b"not a dir").expect("write file parent");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&file_parent.join("copy.md"), b"x".to_vec(), 14),
        SelectedFileWriteOutcome::ParentNotDirectory
    );
    assert_eq!(snapshot_tree(fixture.root()), before);

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final parent symlink");
    assert_eq!(
        write(&final_link.join("copy.md"), b"x".to_vec(), 15),
        SelectedFileWriteOutcome::UnsafePath
    );
    assert!(!real.join("copy.md").exists());

    let ancestor_link = fixture.path("ancestor-link");
    symlink(&real, &ancestor_link).expect("ancestor symlink");
    assert_eq!(
        write(&ancestor_link.join("sub/copy.md"), b"x".to_vec(), 16),
        SelectedFileWriteOutcome::UnsafePath
    );
    assert!(!real.join("sub").join("copy.md").exists());

    let dangling_link = fixture.path("dangling-parent");
    symlink(fixture.path("no-such-parent"), &dangling_link).expect("dangling parent symlink");
    assert_eq!(
        write(&dangling_link.join("copy.md"), b"x".to_vec(), 17),
        SelectedFileWriteOutcome::UnsafePath
    );
    assert!(!fixture.path("no-such-parent").exists());
}

#[test]
fn permission_denied_parent_is_classified_or_reported_blocked_for_root() {
    let fixture = Fixture::new("permission");
    let denied = fixture.dir("denied");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let path = denied.join("copy.md");
    let outcome = write(&path, b"x".to_vec(), 18);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    match outcome {
        SelectedFileWriteOutcome::PermissionDenied => assert!(!path.exists()),
        SelectedFileWriteOutcome::Created => {
            let _ = fs::remove_file(&path);
            eprintln!("blocked: euid 0 bypasses parent permission checks");
        }
        other => panic!("unexpected permission outcome: {other:?}"),
    }
}

#[test]
fn invalid_targets_and_requests_never_touch_disk() {
    let fixture = Fixture::new("validation");
    let base = fixture.dir("base");
    let before = snapshot_tree(fixture.root());
    let long_leaf = format!("{}.md", "a".repeat(MAX_SELECTED_FILE_NAME_BYTES));
    let raw_cases: Vec<(std::ffi::OsString, SelectedFileTargetError)> = vec![
        (std::ffi::OsString::from(""), SelectedFileTargetError::Empty),
        (
            std::ffi::OsString::from("relative.md"),
            SelectedFileTargetError::Relative,
        ),
        (
            std::ffi::OsString::from("/"),
            SelectedFileTargetError::RootPath,
        ),
        (
            std::ffi::OsString::from("/tmp/x.md/"),
            SelectedFileTargetError::TrailingSeparator,
        ),
        (
            std::ffi::OsString::from("/tmp//x.md"),
            SelectedFileTargetError::EmptySegment,
        ),
        (
            std::ffi::OsString::from("/tmp/./x.md"),
            SelectedFileTargetError::CurrentDirectory,
        ),
        (
            std::ffi::OsString::from("/tmp/../x.md"),
            SelectedFileTargetError::ParentDirectory,
        ),
        (
            std::ffi::OsString::from_vec(b"/tmp/nul\0x.md".to_vec()),
            SelectedFileTargetError::NulByte,
        ),
        (
            std::ffi::OsString::from_vec(b"/tmp/\xff.md".to_vec()),
            SelectedFileTargetError::InvalidLeafEncoding,
        ),
        (
            std::ffi::OsString::from("/tmp/note.txt"),
            SelectedFileTargetError::UnsupportedExtension,
        ),
        (
            std::ffi::OsString::from(format!("/tmp/{long_leaf}")),
            SelectedFileTargetError::LeafTooLong,
        ),
    ];
    for (raw, expected) in raw_cases {
        let shown = String::from_utf8_lossy(raw.as_os_str().as_bytes()).into_owned();
        let error = SelectedFileTarget::new(raw).expect_err("invalid target must be rejected");
        assert_eq!(error, expected);
        let rendered = format!("{error} {error:?}");
        if !shown.is_empty() {
            assert!(!rendered.contains(&shown), "{rendered}");
        }
        assert!(!rendered.to_lowercase().contains("os error"), "{rendered}");
    }
    let valid = target_for(&base.join("valid.md"));
    assert_eq!(
        SelectedFileWriteRequest::new(valid.clone(), b"x".to_vec(), 0).unwrap_err(),
        SelectedFileWriteRequestError::ZeroAttempt
    );
    assert_eq!(
        SelectedFileWriteRequest::new(valid, vec![0u8; MAX_SELECTED_FILE_BYTES + 1], 1)
            .unwrap_err(),
        SelectedFileWriteRequestError::BytesTooLong
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn cancelled_copy_writes_nothing() {
    let fixture = Fixture::new("cancel");
    let base = fixture.dir("base");
    fs::write(base.join("sentinel.bin"), b"sentinel").expect("write sentinel");
    let path = base.join("cancelled.md");
    let before = snapshot_tree(fixture.root());
    let cancel = CancelFlag::new();
    cancel.cancel();
    let request = request_for(&path, b"never written".to_vec(), 19);
    assert_eq!(
        port().write_new_file(&request, &cancel),
        SelectedFileWriteOutcome::Cancelled
    );
    assert!(!path.exists());
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn errors_do_not_echo_raw_paths_or_os_strings() {
    let fixture = Fixture::new("no-leak");
    let secret = "selected-secret-raw-\u{00e9}";
    let path = fixture.path(secret).join("copy.md");
    let outcome = write(&path, b"x".to_vec(), 20);
    assert_eq!(outcome, SelectedFileWriteOutcome::ParentMissing);
    let rendered = format!("{outcome} {outcome:?}");
    assert_eq!(rendered, "ParentMissing ParentMissing");
    assert!(!rendered.contains(secret));
    assert!(!rendered.to_lowercase().contains("os error"));
    assert!(!rendered.contains("No such file"));

    let target = target_for(&fixture.path("debug-check.md"));
    let debug = format!("{target:?}");
    assert!(debug.contains("raw_len="));
    assert!(!debug.contains("debug-check"));
    let request = SelectedFileWriteRequest::new(target, b"hidden note bytes\0\xff".to_vec(), 21)
        .expect("valid request");
    let debug = format!("{request:?}");
    assert!(debug.contains("attempt=21"));
    assert!(!debug.contains("hidden note bytes"));
    assert!(!debug.contains("debug-check"));
}

#[test]
fn concurrent_writers_publish_only_one_new_file() {
    for race in 0..4 {
        let fixture = Fixture::new(&format!("race-{race}"));
        let base = fixture.dir("base");
        let path = base.join("race.md");
        let first_bytes = format!("race-{race}-first").into_bytes();
        let second_bytes = format!("race-{race}-second").into_bytes();
        let first_request = request_for(&path, first_bytes.clone(), race * 2 + 1);
        let second_request = request_for(&path, second_bytes.clone(), race * 2 + 2);
        let barrier = Arc::new(Barrier::new(2));
        let outcomes = thread::scope(|scope| {
            let first_barrier = Arc::clone(&barrier);
            let first = scope.spawn(move || {
                first_barrier.wait();
                port().write_new_file(&first_request, &CancelFlag::new())
            });
            let second_barrier = Arc::clone(&barrier);
            let second = scope.spawn(move || {
                second_barrier.wait();
                port().write_new_file(&second_request, &CancelFlag::new())
            });
            [
                first.join().expect("first writer"),
                second.join().expect("second writer"),
            ]
        });
        let created = outcomes
            .iter()
            .filter(|outcome| **outcome == SelectedFileWriteOutcome::Created)
            .count();
        let exists = outcomes
            .iter()
            .filter(|outcome| **outcome == SelectedFileWriteOutcome::TargetExists)
            .count();
        assert_eq!((created, exists), (1, 1), "race {race}: {outcomes:?}");
        let stored = fs::read(&path).expect("read winner");
        assert!(stored == first_bytes || stored == second_bytes);
        assert_eq!(base_names(&base), vec!["race.md"]);
    }
}

#[test]
fn failed_operations_preserve_sentinels_and_existing_files() {
    let fixture = Fixture::new("snapshots");
    let base = fixture.dir("base");
    fs::write(base.join("sentinel.bin"), b"sentinel\0\xff").expect("write sentinel");
    fs::write(base.join("existing.md"), b"keep me").expect("write existing");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&base.join("existing.md"), b"overwrite".to_vec(), 30),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(
        write(&fixture.path("missing/copy.md"), b"x".to_vec(), 31),
        SelectedFileWriteOutcome::ParentMissing
    );
    assert_eq!(
        write(&base.join("existing.md/child.md"), b"x".to_vec(), 32),
        SelectedFileWriteOutcome::ParentNotDirectory
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}
