use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::print_service::PrintServiceRequest;
use nekooffice_storage::selected_file::CancelFlag;

use super::*;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

pub(super) struct TestDir {
    path: PathBuf,
}

impl TestDir {
    pub(super) fn new(tag: &str) -> Self {
        let target =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target");
        let root = fs::canonicalize(&target)
            .unwrap_or(target)
            .join("nko-print-tests");
        fs::create_dir_all(&root).expect("test root");
        let path = root.join(format!(
            "{tag}-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).expect("test base");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("test base mode");
        Self { path }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) fn write_source(base: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = base.join(name);
    fs::write(&path, bytes).expect("write source");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("source mode");
    path
}

pub(super) fn request(path: &Path) -> PrintServiceRequest {
    PrintServiceRequest::new(path.to_path_buf(), Some("Test job"), Some("TestPrinter"))
        .expect("request")
}

pub(super) fn success_outcome() -> LpRunOutcome {
    LpRunOutcome::Exited {
        status: LpExitStatus::Exited(0),
        stdout: b"request id is Test-1 (1 file(s))\n".to_vec(),
        stdout_truncated: false,
        stderr_truncated: false,
    }
}

#[derive(Clone)]
pub(super) struct FakeRunner {
    pub(super) outcomes: Arc<Mutex<VecDeque<LpRunOutcome>>>,
    pub(super) calls: Arc<Mutex<Vec<LpInvocation>>>,
    pub(super) captured: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl FakeRunner {
    pub(super) fn new(outcomes: impl IntoIterator<Item = LpRunOutcome>) -> Self {
        Self {
            outcomes: Arc::new(Mutex::new(outcomes.into_iter().collect())),
            calls: Arc::new(Mutex::new(Vec::new())),
            captured: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(super) fn one(outcome: LpRunOutcome) -> Self {
        Self::new([outcome])
    }

    pub(super) fn calls(&self) -> Vec<LpInvocation> {
        self.calls.lock().expect("calls").clone()
    }

    pub(super) fn captured(&self) -> Vec<Vec<u8>> {
        self.captured.lock().expect("captured").clone()
    }
}

impl LpCommandRunner for FakeRunner {
    fn run(&self, invocation: &LpInvocation, _cancel: &CancelFlag) -> LpRunOutcome {
        if let Ok(bytes) = fs::read(invocation.temp_pdf()) {
            self.captured.lock().expect("captured").push(bytes);
        }
        self.calls.lock().expect("calls").push(invocation.clone());
        self.outcomes
            .lock()
            .expect("outcomes")
            .pop_front()
            .unwrap_or(LpRunOutcome::SpawnFailed { unavailable: true })
    }
}

pub(super) fn service(runner: FakeRunner, base: &Path) -> LinuxLpPrintService<FakeRunner> {
    LinuxLpPrintService::with_runner_and_temp_base(runner, base.to_path_buf())
        .expect("injected base")
}

pub(super) fn assert_source_unchanged(path: &Path, bytes: &[u8]) {
    assert_eq!(fs::read(path).expect("read source"), bytes);
    assert_eq!(
        fs::metadata(path)
            .expect("source metadata")
            .permissions()
            .mode()
            & 0o7777,
        0o600
    );
}

pub(super) fn temp_dir_entries(base: &Path) -> Vec<PathBuf> {
    fs::read_dir(base)
        .expect("read base")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect()
}

mod concurrency;
mod outcome;
mod runner;
mod source;
mod temp;
