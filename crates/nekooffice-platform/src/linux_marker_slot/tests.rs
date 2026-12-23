//! Provider tests for the NKO-118/129 Linux migration marker slot adapter.
//! Exclusive fixtures live under the project target directory; no test touches
//! user data or real XDG directories. Domains are split into errno, filesystem
//! inspection, race/read edges and create-only commit tests.

use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::migration_marker::{
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
};

use super::LinuxMarkerSlotPort;

mod commit;
mod edges;
mod errno;
mod filesystem;
mod inspect;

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
                "nko118-platform-marker-slot-{label}-{}-{}-{}",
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

    pub(super) fn base(&self, name: &str) -> PathBuf {
        self.dir(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub(super) fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko118-platform-marker-slot");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko118-platform-marker-slot");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko118-platform-marker-slot")
}

pub(super) fn port() -> LinuxMarkerSlotPort {
    LinuxMarkerSlotPort::new()
}

pub(super) fn request_for(path: &Path) -> MarkerSlotRequest {
    MarkerSlotRequest::new(path.as_os_str().to_os_string()).expect("valid marker slot base")
}

pub(super) fn inspect(path: &Path) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    port().inspect(&request_for(path))
}

pub(super) fn expect_outcome(
    result: Result<MarkerInspectOutcome, MarkerSlotFailure>,
) -> MarkerInspectOutcome {
    match result {
        Ok(outcome) => outcome,
        Err(error) => panic!("expected inspect outcome, got {error:?}"),
    }
}

pub(super) fn expect_failure(
    result: Result<MarkerInspectOutcome, MarkerSlotFailure>,
) -> MarkerSlotFailure {
    match result {
        Err(error) => error,
        Ok(outcome) => panic!("expected failure, got {outcome:?}"),
    }
}

pub(super) fn present_bytes(outcome: MarkerInspectOutcome) -> Vec<u8> {
    match outcome {
        MarkerInspectOutcome::Present(bytes) => bytes.bytes().to_vec(),
        MarkerInspectOutcome::Absent => panic!("expected present marker bytes, got absent"),
    }
}

pub(super) fn bind_failure(path: &Path) -> MarkerSlotFailure {
    match port().bind_commit_port(&request_for(path)) {
        Err(error) => error,
        Ok(_) => panic!("expected bind_commit_port failure for {path:?}"),
    }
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

/// Snapshot everything except atime: reads may update access time, but must
/// never change modes, ownership, sizes, mtime/ctime, link targets or bytes.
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

pub(super) fn raw_path_contains(path: &Path, needle: &str) -> bool {
    String::from_utf8_lossy(path.as_os_str().as_bytes()).contains(needle)
}
