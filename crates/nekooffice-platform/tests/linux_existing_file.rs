//! NKO-101/102/103 real-disk tests for the read-only existing-target check
//! and the create-with-baseline path. Every fixture is exclusive under the
//! project target directory; reads may update atime and snapshots exclude it.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_platform::{LinuxExistingFilePort, LinuxSelectedFilePort};
use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome as Outcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    MAX_EXISTING_FILE_BYTES,
};
use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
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
            .join("nko-existing-file")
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
        Self { root: base }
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

fn target_for(path: &Path) -> SelectedFileTarget {
    SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("valid selected target")
}

fn write_request(path: &Path, bytes: Vec<u8>, attempt: u64) -> SelectedFileWriteRequest {
    SelectedFileWriteRequest::new(target_for(path), bytes, attempt).expect("valid write request")
}

fn check_request(
    path: &Path,
    baseline: &CreatedFileBaseline,
    attempt: u64,
) -> ExistingFileCheckRequest {
    ExistingFileCheckRequest::new(target_for(path), baseline.clone(), attempt)
        .expect("valid check request")
}

fn create_baseline(path: &Path, bytes: &[u8], attempt: u64) -> CreatedFileBaseline {
    let request = write_request(path, bytes.to_vec(), attempt);
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    assert!(
        creation.not_created_outcome().is_none(),
        "baseline creation failed: {:?}",
        creation.not_created_outcome()
    );
    creation
        .created_baseline()
        .expect("created file must have a baseline")
        .clone()
}

fn check(path: &Path, baseline: &CreatedFileBaseline, attempt: u64) -> Outcome {
    LinuxExistingFilePort::new()
        .check_existing(&check_request(path, baseline, attempt), &CancelFlag::new())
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
        .expect("read fixture dir")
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
fn create_with_baseline_matches_read_only_check_and_old_create_is_unchanged() {
    let fixture = Fixture::new("closed-loop");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let bytes = b"first saved bytes\0\xff".to_vec();
    let before = snapshot_dir(&base);

    let baseline = create_baseline(&path, &bytes, 1);
    assert!(!baseline.identity().0.is_empty());
    assert!(!baseline.content().0.is_empty());
    assert!(baseline.identity().0.starts_with("linux:"));
    assert_eq!(fs::read(&path).expect("bytes"), bytes);
    let after_create = snapshot_dir(&base);
    assert_eq!(after_create.len(), 1);
    assert_eq!(after_create[0].name, "note.md");
    assert_eq!(check(&path, &baseline, 2), Outcome::MatchesBaseline);
    assert_eq!(
        snapshot_dir(&base),
        after_create,
        "read-only check must not change entries except atime"
    );
    let _ = before;

    let old_path = base.join("copy.md");
    let old_request = write_request(&old_path, b"copy".to_vec(), 3);
    assert_eq!(
        LinuxSelectedFilePort::new().write_new_file(&old_request, &CancelFlag::new()),
        nekooffice_storage::selected_file::SelectedFileWriteOutcome::Created
    );
    assert_eq!(fs::read(&old_path).expect("copy"), b"copy");
}

#[test]
fn changed_content_same_content_new_inode_and_metadata_are_changed() {
    let fixture = Fixture::new("changed");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 1);

    fs::write(&path, b"changed").expect("change content");
    assert_eq!(check(&path, &baseline, 2), Outcome::Changed);

    let other = base.join("other.md");
    fs::write(&other, b"baseline").expect("other bytes");
    fs::rename(&other, &path).expect("replace inode with same content");
    assert_eq!(check(&path, &baseline, 3), Outcome::Changed);

    let fixture = Fixture::new("changed-metadata");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 4);
    let before_mode = fs::metadata(&path).expect("metadata").mode() & 0o777;
    let changed_mode = if before_mode == 0o644 { 0o400 } else { 0o644 };
    fs::set_permissions(&path, fs::Permissions::from_mode(changed_mode)).expect("change mode");
    let after_mode = fs::metadata(&path).expect("metadata").mode() & 0o777;
    assert_eq!(after_mode, changed_mode);
    assert_ne!(after_mode, before_mode, "mode fixture must actually change");
    assert_eq!(check(&path, &baseline, 5), Outcome::Changed);
}

#[test]
fn same_identity_with_forged_content_or_identity_is_changed_with_control() {
    let fixture = Fixture::new("baseline-parts");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 1);
    let original_content = baseline.content().clone();
    let original_identity = baseline.identity().clone();

    assert_eq!(
        check(&path, &baseline, 2),
        Outcome::MatchesBaseline,
        "identity and content both match"
    );
    let forged_content = CreatedFileBaseline::new(
        original_identity.clone(),
        nekooffice_storage::Fingerprint("forged-content".to_owned()),
    )
    .expect("non-empty forged content");
    assert_eq!(
        check(&path, &forged_content, 3),
        Outcome::Changed,
        "matching identity with different content must be Changed"
    );
    let forged_identity = CreatedFileBaseline::new(
        nekooffice_storage::TargetIdentity("linux:forged".to_owned()),
        original_content,
    )
    .expect("non-empty forged identity");
    assert_eq!(
        check(&path, &forged_identity, 4),
        Outcome::Changed,
        "different identity with matching content must be Changed"
    );
}

#[test]
fn missing_symlink_fifo_directory_hardlink_and_special_files_are_classified_without_writes() {
    let fixture = Fixture::new("unsafe-types");
    let base = fixture.dir("base");
    let path = base.join("note.md");
    let baseline = create_baseline(&path, b"baseline", 1);

    fs::remove_file(&path).expect("remove target");
    let before_check = snapshot_dir(&base);
    assert_eq!(check(&path, &baseline, 2), Outcome::Missing);
    assert_eq!(snapshot_dir(&base), before_check);

    let victim = fixture.path("victim.bin");
    fs::write(&victim, b"victim").expect("victim");
    symlink(&victim, &path).expect("symlink target");
    assert_eq!(check(&path, &baseline, 3), Outcome::Unsafe);
    assert_eq!(fs::read(&victim).expect("victim bytes"), b"victim");
    fs::remove_file(&path).expect("remove symlink");

    let directory = base.join("dir.md");
    fs::create_dir(&directory).expect("directory target");
    assert_eq!(check(&directory, &baseline, 4), Outcome::Unsafe);
    fs::remove_dir_all(&directory).expect("remove directory");

    let fifo = base.join("pipe.md");
    mkfifoat(CWD, &fifo, Mode::RUSR | Mode::WUSR).expect("fifo");
    let fixture_path = fifo.clone();
    let baseline_clone = baseline.clone();
    let cancel = CancelFlag::new();
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let outcome = LinuxExistingFilePort::new()
            .check_existing(&check_request(&fixture_path, &baseline_clone, 5), &cancel);
        let _ = sender.send(outcome);
    });
    let outcome = receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("FIFO check must not block");
    worker.join().expect("worker");
    assert_eq!(outcome, Outcome::Unsafe);
    fs::remove_file(&fifo).expect("remove fifo");

    let hard = base.join("hard.md");
    let hard_baseline = create_baseline(&hard, b"baseline", 6);
    let link = base.join("note-link.md");
    fs::hard_link(&hard, &link).expect("hardlink");
    assert_eq!(check(&hard, &hard_baseline, 7), Outcome::Unsafe);
    fs::remove_file(&link).expect("remove hardlink");
    fs::remove_file(&hard).expect("remove hard");

    let device = base.join("device.md");
    match mknodat(
        CWD,
        &device,
        FileType::CharacterDevice,
        Mode::RUSR | Mode::WUSR,
        makedev(1, 3),
    ) {
        Ok(()) => {
            assert_eq!(check(&device, &baseline, 8), Outcome::Unsafe);
            fs::remove_file(&device).expect("remove device");
        }
        Err(error) => eprintln!("blocked: device fixture unavailable: {error:?}"),
    }

    if let Ok(listener) = UnixListener::bind(base.join("socket.md")) {
        let socket = base.join("socket.md");
        assert_eq!(check(&socket, &baseline, 9), Outcome::Unsafe);
        drop(listener);
        fs::remove_file(&socket).expect("remove socket");
    } else {
        eprintln!("blocked: unix socket fixture unavailable");
    }
}

#[test]
fn parent_failures_permissions_oversize_and_cancel_are_classified() {
    let fixture = Fixture::new("parents");
    let base = fixture.dir("base");
    let baseline = create_baseline(&base.join("existing.md"), b"x", 1);

    let missing = fixture.path("missing/note.md");
    assert_eq!(check(&missing, &baseline, 2), Outcome::ParentMissing);
    assert!(!fixture.path("missing").exists());

    let parent_file = fixture.path("parent-file");
    fs::write(&parent_file, b"not a directory").expect("parent file");
    assert_eq!(
        check(&parent_file.join("note.md"), &baseline, 3),
        Outcome::ParentNotDirectory
    );
    assert_eq!(
        fs::read(&parent_file).expect("parent file bytes"),
        b"not a directory"
    );

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("sub");
    let link = fixture.path("parent-link");
    symlink(&real, &link).expect("parent symlink");
    assert_eq!(
        check(&link.join("sub/note.md"), &baseline, 4),
        Outcome::UnsafePath
    );
    assert!(!real.join("sub/note.md").exists());

    let oversized = base.join("oversized.md");
    let oversized_baseline = create_baseline(&oversized, b"small", 5);
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&oversized)
        .expect("open oversized");
    file.set_len((MAX_EXISTING_FILE_BYTES + 1) as u64)
        .expect("sparse oversized file");
    drop(file);
    assert_eq!(check(&oversized, &oversized_baseline, 6), Outcome::Changed);

    let target = base.join("cancel.md");
    let cancel_baseline = create_baseline(&target, b"cancel", 7);
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        LinuxExistingFilePort::new()
            .check_existing(&check_request(&target, &cancel_baseline, 8), &cancel),
        Outcome::Cancelled
    );

    let denied = fixture.dir("denied");
    let denied_target = denied.join("note.md");
    let denied_baseline = create_baseline(&denied_target, b"x", 9);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let outcome = check(&denied_target, &denied_baseline, 10);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    if geteuid().as_raw() == 0 {
        eprintln!("blocked: euid 0 bypasses parent permission checks");
    } else {
        assert_eq!(outcome, Outcome::PermissionDenied);
    }

    let unreadable = base.join("unreadable.md");
    let unreadable_baseline = create_baseline(&unreadable, b"unreadable", 11);
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).expect("chmod 000 file");
    let outcome = check(&unreadable, &unreadable_baseline, 12);
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600)).expect("restore file mode");
    if geteuid().as_raw() == 0 {
        eprintln!("blocked: euid 0 bypasses leaf permission checks");
    } else {
        assert_eq!(outcome, Outcome::PermissionDenied);
    }
}
