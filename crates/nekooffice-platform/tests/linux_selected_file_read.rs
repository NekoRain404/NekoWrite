//! Real-disk tests for reading one selected Markdown file. Reads may update
//! atime; snapshots deliberately exclude atime and prove nothing else changed.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_platform::{
    CancelFlag, ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    LinuxExistingFilePort, LinuxSelectedFileReadPort, MAX_SELECTED_FILE_BYTES,
    SelectedFileReadOutcome as Outcome, SelectedFileReadPort, SelectedFileReadRequest,
    SelectedFileReadSnapshot, SelectedFileTarget,
};
use rustix::fs::{CWD, FileType, Mode, makedev, mkfifoat, mknodat};
use rustix::process::geteuid;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("nko-selected-read")
            .join(format!(
                "{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock")
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&base).expect("create fixture root");
        let root = fs::canonicalize(&base).expect("canonical fixture root");
        Self { root }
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

fn target(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("valid target")
}

fn read(path: &Path, attempt: u64) -> Outcome {
    let request = SelectedFileReadRequest::new(target(path), attempt).expect("valid request");
    LinuxSelectedFileReadPort::new().read_existing_file(&request, &CancelFlag::new())
}

fn read_snapshot(path: &Path) -> SelectedFileReadSnapshot {
    match read(path, 1) {
        Outcome::Read(snapshot) => snapshot,
        other => panic!("expected read, got {other:?}"),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct EntrySnapshot {
    name: String,
    mode: u32,
    uid: u32,
    gid: u32,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    ino: u64,
    nlink: u64,
    bytes: Option<Vec<u8>>,
    link_target: Option<PathBuf>,
}

fn snapshot_dir(dir: &Path) -> Vec<EntrySnapshot> {
    let mut entries = fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| entry.expect("entry").path())
        .collect::<Vec<_>>();
    entries.sort();
    entries
        .into_iter()
        .map(|path| {
            let metadata = fs::symlink_metadata(&path).expect("metadata");
            EntrySnapshot {
                name: path
                    .file_name()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned(),
                mode: metadata.mode(),
                uid: metadata.uid(),
                gid: metadata.gid(),
                size: metadata.size(),
                mtime: (metadata.mtime(), metadata.mtime_nsec()),
                ctime: (metadata.ctime(), metadata.ctime_nsec()),
                ino: metadata.ino(),
                nlink: metadata.nlink(),
                bytes: metadata
                    .file_type()
                    .is_file()
                    .then(|| fs::read(&path).expect("bytes")),
                link_target: metadata
                    .file_type()
                    .is_symlink()
                    .then(|| fs::read_link(&path).expect("link")),
            }
        })
        .collect()
}

#[test]
fn reads_empty_opaque_and_exact_max_bytes_and_matches_existing_check() {
    let fixture = Fixture::new("closed-loop");
    let path = fixture.path("note.md");
    fs::write(&path, b"first\0\xffbytes").expect("write target");
    let before = snapshot_dir(&fixture.root);
    let snapshot = read_snapshot(&path);
    assert_eq!(snapshot.bytes(), b"first\0\xffbytes");
    assert_eq!(snapshot.object().identity(), snapshot.baseline().identity());
    assert_eq!(read_snapshot(&path).object(), snapshot.object());
    assert_eq!(snapshot_dir(&fixture.root), before, "except atime");

    let check_request =
        ExistingFileCheckRequest::new(target(&path), snapshot.baseline().clone(), 77)
            .expect("existing check request");
    assert_eq!(
        LinuxExistingFilePort::new().check_existing(&check_request, &CancelFlag::new()),
        ExistingFileCheckOutcome::MatchesBaseline
    );

    let empty = fixture.path("empty.mdx");
    fs::write(&empty, b"").expect("empty file");
    assert_eq!(read_snapshot(&empty).bytes(), b"");
    assert_eq!(snapshot_dir(&fixture.root).len(), 2, "no temp files");

    let max = fixture.path("max.md");
    let bytes = vec![0x5a; MAX_SELECTED_FILE_BYTES];
    fs::write(&max, &bytes).expect("max file");
    let snapshot = read_snapshot(&max);
    assert_eq!(snapshot.bytes().len(), MAX_SELECTED_FILE_BYTES);
    assert_eq!(snapshot.bytes(), bytes.as_slice());
}

#[test]
fn hardlinks_share_full_identity_but_existing_check_still_rejects_nlink() {
    let fixture = Fixture::new("hardlinks");
    let path = fixture.path("original.md");
    fs::write(&path, b"same content").expect("write");
    let alias = fixture.path("alias.md");
    fs::hard_link(&path, &alias).expect("hardlink");

    let first = read_snapshot(&path);
    let second = read_snapshot(&alias);
    assert_eq!(first.bytes(), b"same content");
    assert_eq!(second.bytes(), b"same content");
    assert_eq!(first.object(), second.object());
    assert_eq!(first.baseline(), second.baseline());

    let check_request =
        ExistingFileCheckRequest::new(target(&path), first.baseline().clone(), 9).expect("req");
    assert_eq!(
        LinuxExistingFilePort::new().check_existing(&check_request, &CancelFlag::new()),
        ExistingFileCheckOutcome::Unsafe,
        "B intentionally rejects nlink > 1"
    );

    let other = fixture.path("other.md");
    fs::write(&other, b"same content").expect("write other");
    let other_snapshot = read_snapshot(&other);
    assert_ne!(first.object(), other_snapshot.object());

    let before_objects = read_snapshot(&path);
    let mode = fs::metadata(&path).expect("meta").mode() & 0o777;
    let changed = if mode == 0o644 { 0o600 } else { 0o644 };
    fs::set_permissions(&path, fs::Permissions::from_mode(changed)).expect("chmod");
    let after_objects = read_snapshot(&path);
    assert_ne!(
        before_objects.object(),
        after_objects.object(),
        "same inode with changed metadata must not dedup"
    );
    assert_eq!(before_objects.bytes(), after_objects.bytes());
}

#[test]
fn missing_symlink_directory_fifo_and_special_files_are_refused_without_blocking() {
    let fixture = Fixture::new("unsafe");
    let base = fixture.root.join("base");
    fs::create_dir(&base).expect("base");

    let missing = base.join("missing.md");
    assert_eq!(read(&missing, 1), Outcome::Missing);

    let victim = fixture.path("victim.bin");
    fs::write(&victim, b"untouched").expect("victim");
    let link = base.join("link.md");
    symlink(&victim, &link).expect("symlink");
    assert_eq!(read(&link, 2), Outcome::Unsafe);
    assert_eq!(fs::read(&victim).expect("victim bytes"), b"untouched");

    let real = fixture.root.join("real");
    fs::create_dir(&real).expect("real parent");
    let ancestor = fixture.root.join("ancestor");
    symlink(&real, &ancestor).expect("ancestor symlink");
    assert_eq!(read(&ancestor.join("note.md"), 3), Outcome::UnsafePath);

    let directory = base.join("dir.md");
    fs::create_dir(&directory).expect("directory");
    assert_eq!(read(&directory, 4), Outcome::Unsafe);

    let fifo = base.join("fifo.md");
    mkfifoat(CWD, &fifo, Mode::RUSR | Mode::WUSR).expect("fifo");
    let fifo_for_thread = fifo.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _ = sender.send(read(&fifo_for_thread, 5));
    });
    let outcome = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("FIFO must not block");
    worker.join().expect("worker");
    assert_eq!(outcome, Outcome::Unsafe);
    fs::remove_file(&fifo).expect("remove fifo");

    let device = base.join("device.md");
    match mknodat(
        CWD,
        &device,
        FileType::CharacterDevice,
        Mode::RUSR | Mode::WUSR,
        makedev(1, 3),
    ) {
        Ok(()) => {
            assert_eq!(read(&device, 6), Outcome::Unsafe);
            fs::remove_file(&device).expect("remove device");
        }
        Err(error) => eprintln!("blocked: device fixture unavailable: {error:?}"),
    }

    let socket = base.join("socket.md");
    match UnixListener::bind(&socket) {
        Ok(_listener) => {
            assert_eq!(read(&socket, 7), Outcome::Unsafe);
            fs::remove_file(&socket).expect("remove socket");
        }
        Err(error) => eprintln!("blocked: unix socket fixture unavailable: {error:?}"),
    }
}

#[test]
fn parent_failures_permissions_initial_oversize_and_no_writes_are_classified() {
    let fixture = Fixture::new("parents");
    let base = fixture.root.join("base");
    fs::create_dir(&base).expect("base");

    assert_eq!(
        read(&fixture.root.join("missing/note.md"), 1),
        Outcome::ParentMissing
    );
    assert!(!fixture.root.join("missing").exists());

    let parent_file = fixture.root.join("parent-file");
    fs::write(&parent_file, b"not a dir").expect("parent file");
    assert_eq!(
        read(&parent_file.join("note.md"), 2),
        Outcome::ParentNotDirectory
    );
    assert_eq!(fs::read(&parent_file).expect("parent bytes"), b"not a dir");

    let real = fixture.root.join("real");
    fs::create_dir(&real).expect("real");
    let parent_link = fixture.root.join("parent-link");
    symlink(&real, &parent_link).expect("parent symlink");
    assert_eq!(read(&parent_link.join("note.md"), 3), Outcome::UnsafePath);

    let oversized = base.join("oversized.md");
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&oversized)
        .expect("oversized");
    file.set_len((MAX_SELECTED_FILE_BYTES + 1) as u64)
        .expect("sparse");
    drop(file);
    assert_eq!(read(&oversized, 4), Outcome::TooLarge);

    let normal = base.join("normal.md");
    fs::write(&normal, b"normal").expect("normal");
    let before = snapshot_dir(&base);
    assert!(matches!(read(&normal, 5), Outcome::Read(_)));
    assert_eq!(
        snapshot_dir(&base),
        before,
        "read must not add or alter entries except atime"
    );

    let denied = fixture.root.join("denied");
    fs::create_dir(&denied).expect("denied");
    let denied_file = denied.join("note.md");
    fs::write(&denied_file, b"denied").expect("denied file");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod dir");
    let outcome = read(&denied_file, 6);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).expect("restore dir");
    if geteuid().as_raw() == 0 {
        eprintln!("blocked: euid 0 bypasses parent permission checks");
    } else {
        assert_eq!(outcome, Outcome::PermissionDenied);
    }

    let unreadable = base.join("unreadable.md");
    fs::write(&unreadable, b"unreadable").expect("unreadable");
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).expect("chmod file");
    let outcome = read(&unreadable, 7);
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600)).expect("restore file");
    if geteuid().as_raw() == 0 {
        eprintln!("blocked: euid 0 bypasses leaf permission checks");
    } else {
        assert_eq!(outcome, Outcome::PermissionDenied);
    }
}

#[test]
fn pre_cancelled_read_is_cancelled_and_does_not_open() {
    let fixture = Fixture::new("cancel");
    let path = fixture.path("note.md");
    fs::write(&path, b"body").expect("write");
    let request = SelectedFileReadRequest::new(target(&path), 4).expect("request");
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        LinuxSelectedFileReadPort::new().read_existing_file(&request, &cancel),
        Outcome::Cancelled
    );
}
