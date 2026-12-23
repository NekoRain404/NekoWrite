//! Real-filesystem platform tests for the NKO-129 Linux fresh root adapter.
//! Exclusive fixtures live under the project target directory; no test touches
//! user data or real XDG directories. Test cases are split by behavior domain
//! into `tests/create.rs` and `tests/observe.rs`.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::fresh_root::{
    FreshRootCreateOutcome, FreshRootObservation, FreshRootRefusal, FreshRootRequest,
    ROOT_RECORD_LEAF,
};

use super::LinuxFreshRootPort;

mod create;
mod observe;

const TARGET: &str = "nekooffice";
const GUARD_LEGACY: &str = "dev.nekowite.app";
const GUARD_MARKER: &str = "nekooffice.migration";
const FIXED_RECORD: &[u8] = b"NKOROOT\x00fixed platform record bytes\xff\x01";

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = fixture_base();
        fs::create_dir_all(&base).expect("create fixture base");
        let base = fs::canonicalize(&base).expect("canonicalize fixture base");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        for _ in 0..100 {
            let root = base.join(format!(
                "nko129-fresh-root-{label}-{}-{nanos}-{}",
                std::process::id(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture {root:?}: {error}"),
            }
        }
        panic!("could not create exclusive fixture directory");
    }

    fn base(&self) -> PathBuf {
        let base = self.root.join("base");
        fs::create_dir(&base).expect("create fixture base dir");
        base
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

fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko129-platform-fresh-root");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko129-platform-fresh-root");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko129-platform-fresh-root")
}

fn request_for(base: &Path, record: &[u8]) -> FreshRootRequest {
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        TARGET,
        GUARD_LEGACY,
        GUARD_MARKER,
        record.to_vec(),
    )
    .expect("valid fixture request")
}

fn port() -> LinuxFreshRootPort {
    LinuxFreshRootPort::new()
}

fn record_path(base: &Path) -> PathBuf {
    base.join(TARGET).join(ROOT_RECORD_LEAF)
}

fn target_path(base: &Path) -> PathBuf {
    base.join(TARGET)
}

fn entry_names(dir: &Path) -> Vec<String> {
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

fn snapshot_tree(root: &Path) -> Vec<(PathBuf, u32, Vec<u8>)> {
    fn visit(path: &Path, out: &mut Vec<(PathBuf, u32, Vec<u8>)>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let mode = metadata.mode();
        if metadata.file_type().is_dir() {
            out.push((path.to_path_buf(), mode, Vec::new()));
            let mut children = fs::read_dir(path)
                .expect("read dir")
                .map(|entry| entry.expect("entry").path())
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                visit(&child, out);
            }
        } else if metadata.file_type().is_file() {
            out.push((
                path.to_path_buf(),
                mode,
                fs::read(path).expect("read bytes"),
            ));
        } else {
            out.push((path.to_path_buf(), mode, Vec::new()));
        }
    }
    let mut out = Vec::new();
    visit(root, &mut out);
    out
}

fn refusal(outcome: &FreshRootCreateOutcome) -> Option<FreshRootRefusal> {
    match outcome {
        FreshRootCreateOutcome::RefusedNoChange(reason) => Some(*reason),
        _ => None,
    }
}

fn created_observation(outcome: FreshRootCreateOutcome) -> FreshRootObservation {
    match outcome {
        FreshRootCreateOutcome::CreatedConfirmed(observation) => observation,
        other => panic!("expected CreatedConfirmed, got {other:?}"),
    }
}
