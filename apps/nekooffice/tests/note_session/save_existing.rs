use super::*;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::{Condvar, Mutex};

use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteOutcome, SelectedFileWriteRequest,
};

#[path = "save_existing/flow.rs"]
mod flow;
#[path = "save_existing/guards.rs"]
mod guards;
#[path = "save_existing/replace.rs"]
mod replace;

pub(super) use super::save_copy::{
    FakePort, Gate, PortStep, ReleaseOnDrop, SUCCESS_TEXT, VALID_PATH, test_baseline,
};
pub(super) use super::save_new::{
    BOUND_DIRTY, CLOSE_PENDING, CLOSE_RECONCILING, REASON_BOUND_CLEAN, REASON_COPY_PENDING,
    REASON_LEASE_BUSY, REASON_RECONCILING, REASON_SAVE_PENDING, RECONCILING, SAVE_AVAILABLE,
    SAVE_DISABLED, SAVED_STATUS, TARGETLESS_CLEAN, UNKNOWN, assert_visible_layout,
    paste_editor as paste, save_path, wait_save_error, wait_save_status,
};

pub(super) const BOUND_SAVE_LABEL: &str = "Save";
pub(super) const SAVING: &str = "Saving…";
pub(super) const REPLACE_SAVED: &str = "Saved to the file.";
pub(super) const REPLACE_STILL_DIRTY: &str =
    "Saved the captured version; newer edits are still unsaved.";
pub(super) const REPLACE_CHANGED: &str = "The file or its folder changed on disk since it was last saved; nothing was overwritten. Use Save a copy to keep your version.";
pub(super) const REPLACE_MISSING: &str = "The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const REPLACE_UNSAFE: &str = "The saved file is not a safe single-link regular file owned by you; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_UNSAFE_METADATA: &str = "The saved file's permissions, ownership, ACL, or extended attributes cannot be preserved safely; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_UNSAFE_PARENT: &str = "The saved file's folder is not safe for atomic replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_PARENT_MISSING: &str = "The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const REPLACE_PARENT_NOT_DIRECTORY: &str = "The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const REPLACE_UNSAFE_PATH: &str = "The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_PERMISSION: &str = "The saved file or its folder could not be written: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_UNSUPPORTED: &str = "Safe replacement is not supported for this file or filesystem; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_RECOVERY_FAILED: &str = "The current version could not be preserved for safe replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_STAGE_FAILED: &str = "The new version could not be prepared for safe replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_FAILED: &str = "The file could not be saved because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_CANCELLED: &str =
    "Saving was cancelled before the file was replaced; nothing was overwritten.";
pub(super) const REPLACE_UNKNOWN: &str = "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown. The previous version is retained for reconciliation and is not shown as a confirmed backup.";
pub(super) const REPLACE_WORKER_PANIC: &str = "The save worker stopped unexpectedly. The file may or may not have been replaced; saving and closing are blocked because the result is unknown.";
pub(super) const PREFLIGHT_UNSAFE: &str = "The saved path is not a safe single-link regular file; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const PREFLIGHT_PERMISSION: &str = "The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const PREFLIGHT_UNSUPPORTED: &str = "Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const PREFLIGHT_OS_ERROR: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";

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
    pub(super) baseline: CreatedFileBaseline,
    pub(super) bytes: Vec<u8>,
    pub(super) attempt: u64,
    pub(super) cancel: CancelFlag,
}

struct ReplaceState {
    script: Mutex<VecDeque<ReplaceStep>>,
    calls: Mutex<Vec<ReplaceCall>>,
    ready: Condvar,
}

#[derive(Clone)]
pub(super) struct FakeReplacePort {
    state: Arc<ReplaceState>,
}

impl FakeReplacePort {
    pub(super) fn new(steps: Vec<ReplaceStep>) -> Self {
        Self {
            state: Arc::new(ReplaceState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<ReplaceCall> {
        self.state.calls.lock().expect("replace calls lock").clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("replace calls lock").len()
    }

    pub(super) fn wait_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut calls = self.state.calls.lock().expect("replace calls lock");
        while calls.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(calls, left)
                .expect("replace calls wait");
            calls = guard;
            if result.timed_out() && calls.len() < expected {
                return false;
            }
        }
        true
    }
}

impl ExistingFileReplacePort for FakeReplacePort {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        self.state
            .calls
            .lock()
            .expect("replace calls lock")
            .push(ReplaceCall {
                target: request.target().as_os_str().to_os_string(),
                baseline: request.baseline().clone(),
                bytes: request.bytes().to_vec(),
                attempt: request.attempt(),
                cancel: cancel.clone(),
            });
        self.state.ready.notify_all();
        let step = self
            .state
            .script
            .lock()
            .expect("replace script lock")
            .pop_front();
        match step {
            Some(ReplaceStep::Immediate(outcome)) => outcome,
            Some(ReplaceStep::Blocked { gate, outcome }) => {
                gate.enter_and_wait();
                outcome
            }
            Some(ReplaceStep::Panic) => panic!("scripted existing-file replace worker panic"),
            None => ExistingFileReplaceOutcome::Unavailable,
        }
    }
}

pub(super) fn fresh_baseline(tag: &str) -> CreatedFileBaseline {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-app-replace-baseline");
    std::fs::create_dir_all(&dir).expect("baseline dir");
    let path = dir.join(format!(
        "{tag}-{}-{}.md",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_file(&path);
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let request = SelectedFileWriteRequest::new(target, b"baseline".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation
        .created_baseline()
        .expect("created baseline")
        .clone();
    let _ = std::fs::remove_file(&path);
    baseline
}

pub(super) fn start_existing_app_with_replace(
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
) -> Result<(Headless, FakePort, FakeExistingPort, FakeReplacePort), String> {
    start_existing_app_with_replace_and_history(
        selected_steps,
        existing_steps,
        replace_steps,
        crate::history_fixture::fake_history(),
    )
}

pub(super) fn start_existing_app_with_replace_and_history(
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
    history: Arc<crate::history_fixture::FakeHistory>,
) -> Result<(Headless, FakePort, FakeExistingPort, FakeReplacePort), String> {
    let selected = FakePort::new(selected_steps);
    let existing = FakeExistingPort::new(existing_steps);
    let replace = FakeReplacePort::new(replace_steps);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let selected_port: Arc<dyn nekooffice_platform::SelectedFilePort> = Arc::new(selected.clone());
    let existing_port: Arc<dyn ExistingFileCheckPort> = Arc::new(existing.clone());
    let replace_port: Arc<dyn ExistingFileReplacePort> = Arc::new(replace.clone());
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected_port)
        .with_existing_file_port(existing_port)
        .with_existing_file_replace_port(replace_port)
        .with_history_access(history);
    let app = start_with_props(props)?;
    Ok((app, selected, existing, replace))
}

pub(super) fn start_existing_app(
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
) -> Result<(Headless, FakePort, FakeExistingPort), String> {
    let (app, selected, existing, _) =
        start_existing_app_with_replace(selected_steps, existing_steps, Vec::new())?;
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

pub(super) fn start_bound_dirty_app_with_replace(
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
) -> Result<(Headless, FakePort, FakeExistingPort, FakeReplacePort), String> {
    start_bound_dirty_app_with_history(
        existing_steps,
        replace_steps,
        crate::history_fixture::fake_history(),
    )
}

pub(super) fn start_bound_dirty_app_with_history(
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
    history: Arc<crate::history_fixture::FakeHistory>,
) -> Result<(Headless, FakePort, FakeExistingPort, FakeReplacePort), String> {
    let (mut app, selected, existing, replace) = start_existing_app_with_replace_and_history(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
        existing_steps,
        replace_steps,
        history,
    )?;
    make_bound_dirty(&mut app, &selected, &existing)?;
    Ok((app, selected, existing, replace))
}

pub(super) fn start_bound_dirty_app(
    existing_steps: Vec<ExistingStep>,
) -> Result<(Headless, FakePort, FakeExistingPort), String> {
    let (app, selected, existing, _) =
        start_bound_dirty_app_with_replace(existing_steps, Vec::new())?;
    Ok((app, selected, existing))
}

pub(super) fn dialog_request_count(app: &Headless) -> usize {
    app.screen()
        .file_requests()
        .iter()
        .filter(|request| matches!(request, nsh_core::file_dialog::FileRequest::SaveDialog(_)))
        .count()
}
