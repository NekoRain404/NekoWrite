use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, LinuxSelectedFilePort, SelectedFileCreation, SelectedFilePort,
    SelectedFileTarget, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

pub(super) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(super) fn new(label: &str) -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "nko-tex-save-{label}-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).map_err(|error| format!("create fixture dir: {error}"))?;
        Ok(Self { path })
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub(super) fn entries(&self) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.path).map_err(|error| error.to_string())? {
            names.push(
                entry
                    .map_err(|error| error.to_string())?
                    .file_name()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        names.sort();
        Ok(names)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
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
pub(super) struct PortCall {
    pub(super) target: OsString,
    pub(super) bytes: Vec<u8>,
    pub(super) attempt: u64,
    pub(super) cancel: CancelFlag,
}

#[derive(Clone)]
pub(super) enum PortStep {
    Immediate(SelectedFileCreation),
    Blocked {
        gate: Arc<Gate>,
        creation: SelectedFileCreation,
    },
    Panic,
}

struct PortState {
    script: Mutex<VecDeque<PortStep>>,
    calls: Mutex<Vec<PortCall>>,
}

#[derive(Clone)]
pub(super) struct ScriptedSavePort {
    state: Arc<PortState>,
}

impl ScriptedSavePort {
    pub(super) fn new(steps: Vec<PortStep>) -> Self {
        Self {
            state: Arc::new(PortState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<PortCall> {
        self.state.calls.lock().expect("calls").clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("calls").len()
    }
}

impl SelectedFilePort for ScriptedSavePort {
    fn write_new_file(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        match self.write_new_file_with_baseline(request, cancel) {
            creation if creation.created_baseline().is_some() => SelectedFileWriteOutcome::Created,
            creation => creation
                .not_created_outcome()
                .unwrap_or(SelectedFileWriteOutcome::Unconfirmed),
        }
    }

    fn write_new_file_with_baseline(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileCreation {
        self.state.calls.lock().expect("calls").push(PortCall {
            target: request.target().as_os_str().to_os_string(),
            bytes: request.bytes().to_vec(),
            attempt: request.attempt(),
            cancel: cancel.clone(),
        });
        let step = self
            .state
            .script
            .lock()
            .expect("script")
            .pop_front()
            .expect("scripted selected-file step");
        match step {
            PortStep::Immediate(creation) => creation,
            PortStep::Blocked { gate, creation } => {
                gate.enter_and_wait();
                creation
            }
            PortStep::Panic => panic!("scripted selected-file worker panic"),
        }
    }
}

pub(super) fn real_baseline() -> CreatedFileBaseline {
    let path = std::env::temp_dir().join(format!(
        "nko-tex-save-baseline-{}-{}.tex",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
    let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation.created_baseline().cloned().expect("baseline");
    let _ = std::fs::remove_file(path);
    baseline
}

pub(super) fn created() -> SelectedFileCreation {
    SelectedFileCreation::created(real_baseline())
}

pub(super) fn not_created(outcome: SelectedFileWriteOutcome) -> SelectedFileCreation {
    SelectedFileCreation::not_created(outcome)
}
