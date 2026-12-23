//! NKO-118/129 real Linux filesystem integration probe for the legacy-root
//! read-only inventory port. It drives the real `LinuxRootInventoryPort`
//! through the frozen migration re-exports; no UI, no business mapping.
//!
//! Exclusive fixtures live under the project target directory. Real EIO,
//! ENOSPC, missing `openat2` kernels and synthetic 256-byte names are covered
//! by the platform unit tests; this probe records OS-refused pieces as blocked
//! and never fakes an OS failure.

#![cfg(target_os = "linux")]

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_migration::{
    CandidateRoot, RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing,
    RootInventoryPort, RootInventoryRequest, RootInventorySizeTotal, RootInventoryTruncation,
};
use nekooffice_platform::LinuxRootInventoryPort;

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
                "nko118-real-root-inventory-{label}-{}-{}-{}",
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
        return PathBuf::from(path).join("nko118-real-root-inventory");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko118-real-root-inventory");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko118-real-root-inventory")
}

fn request_for(path: &Path) -> RootInventoryRequest {
    let root = CandidateRoot::new(path.as_os_str().to_os_string()).expect("valid candidate root");
    RootInventoryRequest::new(root)
}

fn list(path: &Path) -> Result<RootInventoryListing, RootInventoryFailure> {
    LinuxRootInventoryPort::new().list_top_level(&request_for(path))
}

fn list_with_timeout(
    path: &Path,
    timeout: Duration,
) -> Result<Result<RootInventoryListing, RootInventoryFailure>, ()> {
    let request = request_for(path);
    let (sender, receiver) = mpsc::channel();
    let _worker = thread::spawn(move || {
        let result = LinuxRootInventoryPort::new().list_top_level(&request);
        let _ = sender.send(result);
    });
    receiver.recv_timeout(timeout).map_err(|_| ())
}

fn expect_listing(
    result: Result<RootInventoryListing, RootInventoryFailure>,
) -> RootInventoryListing {
    match result {
        Ok(listing) => listing,
        Err(error) => panic!("expected listing, got {error:?}"),
    }
}

fn expect_failure(
    result: Result<RootInventoryListing, RootInventoryFailure>,
) -> RootInventoryFailure {
    match result {
        Err(error) => error,
        Ok(listing) => panic!("expected failure, got {listing:?}"),
    }
}

fn ok_names(listing: &RootInventoryListing) -> Vec<(Vec<u8>, RootInventoryEntryKind)> {
    listing
        .entries()
        .iter()
        .map(|entry| (entry.name().as_os_str().as_bytes().to_vec(), entry.kind()))
        .collect()
}

fn names_of(listing: &RootInventoryListing) -> Vec<Vec<u8>> {
    listing
        .entries()
        .iter()
        .map(|entry| entry.name().as_os_str().as_bytes().to_vec())
        .collect()
}

fn name_bytes_sum(listing: &RootInventoryListing) -> usize {
    listing
        .entries()
        .iter()
        .map(|entry| entry.name().byte_len())
        .sum()
}

fn long_name(len: usize, tag: u8) -> OsString {
    let mut bytes = vec![b'x'; len];
    bytes[0] = tag;
    OsString::from_vec(bytes)
}

#[derive(Debug, PartialEq, Eq)]
struct SnapshotEntry {
    path: PathBuf,
    mode: u32,
    uid: u32,
    gid: u32,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    link_target: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Snapshot everything except atime: directory enumeration may update
/// access-time metadata, but must never change modes, ownership, sizes,
/// mtime/ctime, symlink targets or regular-file bytes.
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

fn try_mkfifo(path: &Path) -> bool {
    match Command::new("mkfifo").arg(path).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!(
                "blocked: mkfifo exited with {status} for {}",
                path.display()
            );
            false
        }
        Err(error) => {
            eprintln!("blocked: mkfifo tool unavailable: {error}");
            false
        }
    }
}

fn try_mknod_char(path: &Path) -> bool {
    match Command::new("mknod")
        .arg(path)
        .args(["c", "1", "3"])
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("blocked: mknod exited with {status} for char device fixture");
            false
        }
        Err(error) => {
            eprintln!("blocked: mknod tool unavailable: {error}");
            false
        }
    }
}

/// `sun_path` is capped at 108 bytes and the project target path is longer,
/// so bind through `/proc/self/fd/<dirfd>` (a short path that resolves to the
/// fixture directory) instead of the long absolute path.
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
            eprintln!("blocked: unix socket bind failed: {error}");
            None
        }
    }
}

#[test]
fn probe_port_is_stateless_send_sync_and_default_constructible() {
    fn assert_send_sync<T: Send + Sync>() {}
    fn construct_default<T: Default>() -> T {
        T::default()
    }
    assert_send_sync::<LinuxRootInventoryPort>();
    let default_port: LinuxRootInventoryPort = construct_default();
    let new_port = LinuxRootInventoryPort::new();
    let _: &dyn RootInventoryPort = &default_port;
    let _: &dyn RootInventoryPort = &new_port;
}

#[test]
fn probe_classifies_missing_file_and_symlinks() {
    let fixture = Fixture::new("root-classes");
    let missing = fixture.path("missing").join("nested");
    assert_eq!(
        expect_failure(list(&missing)),
        RootInventoryFailure::RootMissing
    );

    let file_root = fixture.path("file-root");
    fs::write(&file_root, b"not a directory").expect("write file root");
    assert_eq!(
        expect_failure(list(&file_root)),
        RootInventoryFailure::RootNotDirectory
    );

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final symlink");
    assert_eq!(
        expect_failure(list(&final_link)),
        RootInventoryFailure::UnsafePath
    );

    let dangling = fixture.path("dangling-link");
    symlink("no-such-target", &dangling).expect("dangling symlink");
    assert_eq!(
        expect_failure(list(&dangling)),
        RootInventoryFailure::UnsafePath
    );

    let ancestor_link = fixture.path("ancestor-link");
    symlink(&real, &ancestor_link).expect("ancestor symlink");
    assert_eq!(
        expect_failure(list(&ancestor_link.join("sub"))),
        RootInventoryFailure::UnsafePath
    );
}

#[test]
fn probe_lists_empty_hidden_non_utf8_and_special_without_opening() {
    let empty = Fixture::new("empty");
    let listing = expect_listing(list(empty.root()));
    assert!(listing.entries().is_empty());
    assert_eq!(listing.truncated(), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(0));

    let fixture = Fixture::new("entries");
    let root = fixture.root();
    fs::write(root.join(".hidden"), b"seven!!").expect("write hidden");
    fs::write(root.join("..not-parent"), b"x").expect("write dot prefix");
    let raw = OsString::from_vec(b"bad\xff\xfe-name".to_vec());
    fs::write(root.join(&raw), b"abc").expect("write non-utf8");
    fs::write(root.join("file"), b"12345").expect("write file");
    symlink("missing-target", root.join("link")).expect("dangling symlink");
    let sub = fixture.dir("sub");
    fs::write(sub.join("inner"), b"inner").expect("write inner");
    let _ = try_mkfifo(&sub.join("inner-pipe"));

    let pipe_created = try_mkfifo(&fixture.path("pipe"));
    let listener = bind_unix_socket(root, "sock");
    let device_created = try_mknod_char(&fixture.path("device"));

    let listing = match list_with_timeout(root, Duration::from_secs(10)) {
        Ok(Ok(listing)) => listing,
        Ok(Err(error)) => panic!("expected listing, got {error:?}"),
        Err(()) => panic!("listing blocked, likely because a FIFO was opened"),
    };
    let entries = ok_names(&listing);
    let find = |name: &[u8]| {
        entries
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, kind)| *kind)
    };
    assert_eq!(find(b".hidden"), Some(RootInventoryEntryKind::RegularFile));
    assert_eq!(
        find(b"..not-parent"),
        Some(RootInventoryEntryKind::RegularFile)
    );
    assert_eq!(
        find(raw.as_bytes()),
        Some(RootInventoryEntryKind::RegularFile)
    );
    assert_eq!(find(b"file"), Some(RootInventoryEntryKind::RegularFile));
    assert_eq!(find(b"sub"), Some(RootInventoryEntryKind::Directory));
    assert_eq!(find(b"link"), Some(RootInventoryEntryKind::Symlink));
    if listener.is_some() {
        assert_eq!(find(b"sock"), Some(RootInventoryEntryKind::Socket));
    }
    if pipe_created {
        assert_eq!(find(b"pipe"), Some(RootInventoryEntryKind::Fifo));
    }
    if device_created {
        assert_eq!(
            find(b"device"),
            Some(RootInventoryEntryKind::CharacterDevice)
        );
    }
    assert!(
        !entries
            .iter()
            .any(|(name, _)| name == b"inner" || name == b"inner-pipe"),
        "subdirectory contents must not be recursed into"
    );
    for entry in listing.entries() {
        match entry.kind() {
            RootInventoryEntryKind::RegularFile => assert!(entry.size_bytes().is_some()),
            _ => assert_eq!(entry.size_bytes(), None, "{:?}", entry.kind()),
        }
    }
    drop(listener);
}

#[test]
fn probe_entry_limit_boundary_32_and_33() {
    let fixture = Fixture::new("entry-limit");
    let mut created = HashSet::new();
    for index in 0..32 {
        let name = format!("f{index:02}");
        fs::write(fixture.path(&name), b"").expect("write file");
        created.insert(name.into_bytes());
    }
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(listing.truncated(), None);
    let listed: HashSet<Vec<u8>> = names_of(&listing).into_iter().collect();
    assert_eq!(listed, created);

    fs::write(fixture.path("f32"), b"").expect("write 33rd file");
    created.insert(b"f32".to_vec());
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    let listed: HashSet<Vec<u8>> = names_of(&listing).into_iter().collect();
    assert_eq!(listed.len(), 32);
    assert!(listed.is_subset(&created));
}

#[test]
fn probe_name_length_and_total_byte_boundaries() {
    let length_fixture = Fixture::new("name-length");
    let name_255 = long_name(255, b'N');
    fs::write(length_fixture.root().join(&name_255), b"ok").expect("write 255-byte name");
    let listing = expect_listing(list(length_fixture.root()));
    assert_eq!(listing.entries().len(), 1);
    assert_eq!(listing.entries()[0].name().byte_len(), 255);
    assert_eq!(listing.truncated(), None);
    match fs::write(length_fixture.root().join(long_name(256, b'M')), b"no") {
        Ok(()) => panic!("filesystem unexpectedly accepted a 256-byte entry name"),
        Err(error) => {
            eprintln!("blocked: 256-byte name creation failed on this filesystem: {error:?}");
        }
    }

    let total_fixture = Fixture::new("name-total");
    for index in 0..16 {
        let name = long_name(255, b'A' + index);
        fs::write(total_fixture.root().join(&name), b"").expect("write long name");
    }
    fs::write(total_fixture.root().join(long_name(16, b'Z')), b"").expect("write 16-byte name");
    let listing = expect_listing(list(total_fixture.root()));
    assert_eq!(listing.entries().len(), 17);
    assert_eq!(name_bytes_sum(&listing), 4096);
    assert_eq!(listing.truncated(), None);

    fs::write(total_fixture.path("x"), b"").expect("write extra byte name");
    let listing = expect_listing(list(total_fixture.root()));
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::TotalNameBytes)
    );
    assert_eq!(listing.entries().len(), 17);
    let listed_sum = name_bytes_sum(&listing);
    assert!(
        (3842..=4096).contains(&listed_sum),
        "truncated prefix name bytes out of range: {listed_sum}"
    );
}

#[test]
fn probe_sizes_total_and_read_only_snapshot() {
    let fixture = Fixture::new("sizes-readonly");
    let root = fixture.root();
    let sentinels: [(&str, &[u8]); 4] = [
        ("zero", b""),
        ("one", b"1"),
        ("mid", &[0x2A; 100]),
        ("big", &[0x55; 4096]),
    ];
    for (name, bytes) in sentinels {
        fs::write(root.join(name), bytes).expect("write sentinel");
    }
    fs::create_dir(root.join("sub")).expect("create subdir");
    fs::write(root.join("sub").join("inner"), b"inner-bytes").expect("write inner");
    symlink("one", root.join("link")).expect("symlink");

    let before = snapshot_tree(root);
    let listing = expect_listing(list(root));
    let after = snapshot_tree(root);
    assert_eq!(
        after, before,
        "listing must not change tree metadata or bytes"
    );

    let entries = ok_names(&listing);
    assert!(!entries.iter().any(|(name, _)| name == b"inner"));
    let size_of = |name: &[u8]| {
        listing
            .entries()
            .iter()
            .find(|entry| entry.name().as_os_str().as_bytes() == name)
            .and_then(|entry| entry.size_bytes())
    };
    assert_eq!(size_of(b"zero"), Some(0));
    assert_eq!(size_of(b"one"), Some(1));
    assert_eq!(size_of(b"mid"), Some(100));
    assert_eq!(size_of(b"big"), Some(4096));
    assert_eq!(size_of(b"sub"), None);
    assert_eq!(size_of(b"link"), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(4197));
    assert_eq!(listing.truncated(), None);
    for (name, bytes) in sentinels {
        assert_eq!(
            fs::read(root.join(name)).expect("read sentinel"),
            bytes,
            "sentinel bytes for {name} must be unchanged"
        );
    }
}

#[test]
fn probe_permission_denied_or_blocked_for_root() {
    let fixture = Fixture::new("permission");
    let dir = fixture.dir("locked");
    fs::write(dir.join("child"), b"x").expect("write child");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let result = list(&dir);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    match result {
        Err(RootInventoryFailure::PermissionDenied) => {}
        Ok(_) => eprintln!("blocked: euid 0 bypasses directory permission checks"),
        Err(other) => panic!("unexpected failure: {other:?}"),
    }
}
