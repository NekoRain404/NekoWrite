use super::*;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::{Condvar, Mutex};

use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileWriteOutcome,
};

#[path = "save_existing/flow.rs"]
mod flow;
#[path = "save_existing/guards.rs"]
mod guards;

pub(super) use super::save_copy::{
    FakePort, Gate, PortStep, ReleaseOnDrop, SUCCESS_TEXT, VALID_PATH, test_baseline,
};
pub(super) use super::save_new::{
    BOUND_DIRTY, CLOSE_PENDING, CLOSE_RECONCILING, REASON_COPY_PENDING, REASON_LEASE_BUSY,
    REASON_RECONCILING, REASON_SAVE_PENDING, SAVE_AVAILABLE, SAVE_DISABLED, SAVED_STATUS,
    TARGETLESS_CLEAN, UNKNOWN, assert_visible_layout, paste_editor as paste, save_path,
    wait_save_error, wait_save_status,
};

pub(super) const BOUND_SAVE_LABEL: &str = "Save";
pub(super) const CHECKING: &str = "Checking…";
pub(super) const BOUND_SAVE_UNSAFE_REPLACE: &str = "This version cannot safely overwrite an existing file; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_CHANGED: &str = "The file changed on disk since it was first saved; nothing was overwritten. Use Save a copy to keep your version.";
pub(super) const BOUND_SAVE_MISSING: &str = "The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const BOUND_SAVE_UNSAFE: &str = "The saved path is no longer a safe single-link regular file; it was not read or overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_PARENT_MISSING: &str = "The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_PARENT_NOT_DIRECTORY: &str = "The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_UNSAFE_PATH: &str = "The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_PERMISSION: &str = "The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_UNSUPPORTED: &str = "Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_OS_ERROR: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const BOUND_SAVE_CANCELLED: &str =
    "Checking the saved file was cancelled; nothing was overwritten.";
pub(super) const BOUND_SAVE_WORKER_PANIC: &str = "The check worker stopped unexpectedly; nothing was overwritten. Use Save a copy to a new file.";

#[derive(Clone)]
pub(super) enum ExistingStep {
    Immediate(ExistingFileCheckOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: ExistingFileCheckOutcome,
    },
    Panic,
}

#[derive(Clone)]
pub(super) struct ExistingCall {
    pub(super) target: OsString,
    pub(super) baseline: CreatedFileBaseline,
    pub(super) attempt: u64,
    pub(super) cancel: CancelFlag,
}

struct ExistingState {
    script: Mutex<VecDeque<ExistingStep>>,
    calls: Mutex<Vec<ExistingCall>>,
    ready: Condvar,
}

#[derive(Clone)]
pub(super) struct FakeExistingPort {
    state: Arc<ExistingState>,
}

impl FakeExistingPort {
    pub(super) fn new(steps: Vec<ExistingStep>) -> Self {
        Self {
            state: Arc::new(ExistingState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<ExistingCall> {
        self.state.calls.lock().expect("calls lock").clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("calls lock").len()
    }

    pub(super) fn wait_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut calls = self.state.calls.lock().expect("calls lock");
        while calls.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(calls, left)
                .expect("calls wait");
            calls = guard;
            if result.timed_out() && calls.len() < expected {
                return false;
            }
        }
        true
    }
}

impl ExistingFileCheckPort for FakeExistingPort {
    fn check_existing(
        &self,
        request: &ExistingFileCheckRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome {
        self.state
            .calls
            .lock()
            .expect("calls lock")
            .push(ExistingCall {
                target: request.target().as_os_str().to_os_string(),
                baseline: request.baseline().clone(),
                attempt: request.attempt(),
                cancel: cancel.clone(),
            });
        self.state.ready.notify_all();
        let step = self
            .state
            .script
            .lock()
            .expect("script lock")
            .pop_front()
            .expect("scripted existing-file step");
        match step {
            ExistingStep::Immediate(outcome) => outcome,
            ExistingStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
            ExistingStep::Panic => panic!("scripted existing-file worker panic"),
        }
    }
}

pub(super) fn start_existing_app(
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
) -> Result<(Headless, FakePort, FakeExistingPort), String> {
    let selected = FakePort::new(selected_steps);
    let existing = FakeExistingPort::new(existing_steps);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let selected_port: Arc<dyn nekooffice_platform::SelectedFilePort> = Arc::new(selected.clone());
    let existing_port: Arc<dyn ExistingFileCheckPort> = Arc::new(existing.clone());
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected_port)
        .with_existing_file_port(existing_port);
    let app = start_with_props(props)?;
    Ok((app, selected, existing))
}

pub(super) fn make_bound_dirty(
    app: &mut Headless,
    selected: &FakePort,
    existing: &FakeExistingPort,
) -> Result<(), String> {
    new_note(app, false)?;
    save_path(app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(app, SAVED_STATUS)?;
    paste(app, "changed")?;
    assert_eq!(view_text(app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(!present(app, "id:note-save-reason")?);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(existing.call_count(), 0);
    Ok(())
}

pub(super) fn start_bound_dirty_app(
    existing_steps: Vec<ExistingStep>,
) -> Result<(Headless, FakePort, FakeExistingPort), String> {
    let (mut app, selected, existing) = start_existing_app(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
        existing_steps,
    )?;
    make_bound_dirty(&mut app, &selected, &existing)?;
    Ok((app, selected, existing))
}

pub(super) fn dialog_request_count(app: &Headless) -> usize {
    app.screen()
        .file_requests()
        .iter()
        .filter(|request| matches!(request, nsh_core::file_dialog::FileRequest::SaveDialog(_)))
        .count()
}
