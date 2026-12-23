//! Provider tests for the NKO-118/129 Linux read-only inventory adapter.
//! Exclusive fixtures live under the project target directory; no test touches
//! user data or real XDG directories. Domains are split into
//! `tests/errno.rs`, `tests/listing.rs` and `tests/filesystem.rs`.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::root_inventory::{
    RootInventoryEntryKind, RootInventoryPort, RootInventoryRequest,
};
use nekooffice_storage::root_probe::CandidateRoot;

use super::LinuxRootInventoryPort;

mod errno;
mod filesystem;
mod listing;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture {
    root: PathBuf,
}

impl Fixture {
    pub(super) fn new(label: &str) -> Self {
        let base = fixture_base();
        fs::create_dir_all(&base).expect("create fixture base");
        let base = fs::canonicalize(&base).expect("canonicalize fixture base");
        for _ in 0..100 {
            let root = base.join(format!(
                "nko118-platform-root-inventory-{label}-{}-{}-{}",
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

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub(super) fn dir(&self, name: &str) -> PathBuf {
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

pub(super) fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko118-platform-root-inventory");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko118-platform-root-inventory");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko118-platform-root-inventory")
}

pub(super) fn port() -> LinuxRootInventoryPort {
    LinuxRootInventoryPort::new()
}

pub(super) fn request_for(path: &Path) -> RootInventoryRequest {
    let root = CandidateRoot::new(path.as_os_str().to_os_string()).expect("valid candidate root");
    RootInventoryRequest::new(root)
}

pub(super) fn list(
    path: &Path,
) -> Result<
    nekooffice_storage::root_inventory::RootInventoryListing,
    nekooffice_storage::root_inventory::RootInventoryFailure,
> {
    port().list_top_level(&request_for(path))
}

pub(super) fn raw_name(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

/// Unique name of exactly `len` bytes, avoiding `.`/`..` for short lengths.
pub(super) fn long_name(len: usize, tag: u8) -> OsString {
    let mut bytes = vec![b'x'; len];
    bytes[0] = tag;
    OsString::from_vec(bytes)
}

pub(super) fn entry_names_kind(
    listing: &nekooffice_storage::root_inventory::RootInventoryListing,
) -> Vec<(Vec<u8>, RootInventoryEntryKind)> {
    use std::os::unix::ffi::OsStrExt;

    listing
        .entries()
        .iter()
        .map(|entry| (entry.name().as_os_str().as_bytes().to_vec(), entry.kind()))
        .collect()
}

pub(super) fn names_of(
    listing: &nekooffice_storage::root_inventory::RootInventoryListing,
) -> Vec<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;

    listing
        .entries()
        .iter()
        .map(|entry| entry.name().as_os_str().as_bytes().to_vec())
        .collect()
}

pub(super) fn name_bytes_sum(
    listing: &nekooffice_storage::root_inventory::RootInventoryListing,
) -> usize {
    listing
        .entries()
        .iter()
        .map(|entry| entry.name().byte_len())
        .sum()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct SnapshotEntry {
    pub(super) path: PathBuf,
    pub(super) file_type: u32,
    pub(super) mode: u32,
    pub(super) uid: u32,
    pub(super) gid: u32,
    pub(super) size: u64,
    pub(super) mtime: (i64, i64),
    pub(super) ctime: (i64, i64),
    pub(super) link_target: Option<PathBuf>,
    pub(super) bytes: Option<Vec<u8>>,
}

/// Snapshot everything except atime: directory listing and metadata reads may
/// update access-time metadata, but must never change modes, ownership, sizes,
/// mtime/ctime, symlink targets or regular-file bytes.
pub(super) fn snapshot_tree(root: &Path) -> Vec<SnapshotEntry> {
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

pub(super) fn expect_listing(
    result: Result<
        nekooffice_storage::root_inventory::RootInventoryListing,
        nekooffice_storage::root_inventory::RootInventoryFailure,
    >,
) -> nekooffice_storage::root_inventory::RootInventoryListing {
    match result {
        Ok(listing) => listing,
        Err(error) => panic!("expected listing, got {error:?}"),
    }
}

pub(super) fn expect_failure(
    result: Result<
        nekooffice_storage::root_inventory::RootInventoryListing,
        nekooffice_storage::root_inventory::RootInventoryFailure,
    >,
) -> nekooffice_storage::root_inventory::RootInventoryFailure {
    match result {
        Err(error) => error,
        Ok(listing) => panic!("expected failure, got {listing:?}"),
    }
}
