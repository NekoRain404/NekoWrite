use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

pub(super) struct ReplaceFixture {
    dir: PathBuf,
}

impl ReplaceFixture {
    pub(super) fn new(label: &str) -> Result<Self, String> {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-tex-overwrite");
        std::fs::create_dir_all(&base).map_err(|error| format!("create fixture base: {error}"))?;
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("fixture base mode: {error}"))?;
        let dir = base.join(format!(
            "{label}-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).map_err(|error| format!("create fixture dir: {error}"))?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("fixture dir mode: {error}"))?;
        assert_replace_fixture(&dir)?;
        Ok(Self { dir })
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub(super) fn baseline(&self, name: &str) -> Result<CreatedFileBaseline, String> {
        let path = self.path(name);
        let target = SelectedFileTarget::new_tex(path.into_os_string())
            .map_err(|error| format!("{error:?}"))?;
        let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1)
            .map_err(|error| format!("{error:?}"))?;
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        creation
            .created_baseline()
            .cloned()
            .ok_or_else(|| "baseline create failed".to_owned())
    }
}

impl Drop for ReplaceFixture {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn effective_uid() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let line = status
        .lines()
        .find(|line| line.starts_with("Uid:"))
        .expect("Uid line");
    line.split_whitespace()
        .nth(2)
        .expect("effective uid")
        .parse()
        .expect("parse effective uid")
}

pub(super) fn assert_replace_fixture(dir: &Path) -> Result<(), String> {
    let metadata =
        std::fs::symlink_metadata(dir).map_err(|error| format!("fixture stat: {error}"))?;
    if !metadata.is_dir() {
        return Err("replace fixture is not a directory".to_owned());
    }
    let euid = effective_uid();
    if metadata.uid() != euid {
        return Err(format!(
            "replace fixture owner {} != effective uid {euid}",
            metadata.uid()
        ));
    }
    if metadata.mode() & 0o022 != 0 {
        return Err(format!(
            "replace fixture mode must have no group/other write bits: {:o}",
            metadata.mode()
        ));
    }
    let output = std::process::Command::new("stat")
        .args(["-f", "-c", "%T"])
        .arg(dir)
        .output()
        .map_err(|error| format!("run stat -f: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "stat -f failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let fs_type = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !matches!(
        fs_type.as_str(),
        "ext2/ext3" | "ext4" | "btrfs" | "xfs" | "f2fs"
    ) {
        return Err(format!(
            "replace fixture fs type {fs_type:?} is not ext/btrfs/xfs/f2fs"
        ));
    }
    Ok(())
}

pub(super) struct Gate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl Gate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    pub(super) fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = next;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    pub(super) fn release(&self) {
        let mut state = self.state.lock().expect("gate");
        state.1 = true;
        self.ready.notify_all();
    }
}

#[derive(Clone)]
pub(super) enum CheckStep {
    Immediate(ExistingFileCheckOutcome),
}

#[derive(Clone)]
pub(super) struct CheckCall {
    pub(super) target: OsString,
    pub(super) attempt: u64,
}

struct CheckState {
    script: Mutex<VecDeque<CheckStep>>,
    calls: Mutex<Vec<CheckCall>>,
}

#[derive(Clone)]
pub(super) struct ScriptedCheckPort {
    state: Arc<CheckState>,
}

impl ScriptedCheckPort {
    pub(super) fn new(steps: Vec<CheckStep>) -> Self {
        Self {
            state: Arc::new(CheckState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<CheckCall> {
        self.state.calls.lock().expect("check calls").clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("check calls").len()
    }
}

impl ExistingFileCheckPort for ScriptedCheckPort {
    fn check_existing(
        &self,
        request: &ExistingFileCheckRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome {
        self.state
            .calls
            .lock()
            .expect("check calls")
            .push(CheckCall {
                target: request.target().as_os_str().to_os_string(),
                attempt: request.attempt(),
            });
        let step = self
            .state
            .script
            .lock()
            .expect("check script")
            .pop_front()
            .expect("scripted check step");
        match step {
            CheckStep::Immediate(outcome) => outcome,
        }
    }
}

#[derive(Clone)]
pub(super) enum ReplaceStep {
    Immediate(ExistingFileReplaceOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: ExistingFileReplaceOutcome,
    },
    Panic,
}

#[derive(Clone)]
pub(super) struct ReplaceCall {
    pub(super) target: OsString,
    pub(super) bytes: Vec<u8>,
    pub(super) attempt: u64,
}

struct ReplaceState {
    script: Mutex<VecDeque<ReplaceStep>>,
    calls: Mutex<Vec<ReplaceCall>>,
}

#[derive(Clone)]
pub(super) struct ScriptedReplacePort {
    state: Arc<ReplaceState>,
}

impl ScriptedReplacePort {
    pub(super) fn new(steps: Vec<ReplaceStep>) -> Self {
        Self {
            state: Arc::new(ReplaceState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<ReplaceCall> {
        self.state.calls.lock().expect("replace calls").clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("replace calls").len()
    }
}

impl ExistingFileReplacePort for ScriptedReplacePort {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        self.state
            .calls
            .lock()
            .expect("replace calls")
            .push(ReplaceCall {
                target: request.target().as_os_str().to_os_string(),
                bytes: request.bytes().to_vec(),
                attempt: request.attempt(),
            });
        let step = self
            .state
            .script
            .lock()
            .expect("replace script")
            .pop_front()
            .expect("scripted replace step");
        match step {
            ReplaceStep::Immediate(outcome) => outcome,
            ReplaceStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
            ReplaceStep::Panic => panic!("scripted replace worker panic"),
        }
    }
}

#[derive(Clone)]
pub(super) struct CountingReplacePort {
    calls: Arc<AtomicUsize>,
}

impl CountingReplacePort {
    pub(super) fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ExistingFileReplacePort for CountingReplacePort {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        LinuxExistingFileReplacePort::new().replace_existing(request, cancel)
    }
}
