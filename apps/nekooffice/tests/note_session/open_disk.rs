use super::*;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

use nekooffice_platform::{
    CancelFlag, LinuxSelectedFileReadPort, SelectedFileReadOutcome, SelectedFileReadPort,
    SelectedFileReadRequest, SelectedFileReadSnapshot, SelectedFileTarget,
};

#[path = "open_disk/flow.rs"]
mod flow;
#[path = "open_disk/guards.rs"]
mod guards;

pub(super) use super::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop};
pub(super) use super::save_existing::{
    ExistingStep, FakeExistingPort, FakeReplacePort, ReplaceStep,
};

pub(super) const HOME_NOTICE: &str = "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Saving an opened disk file updates that file after a safety check; use Save a copy to create a new file.";
pub(super) const DISK_LABEL: &str = "Open Markdown file…";
pub(super) const MEMORY_LABEL: &str = "Open Markdown file (memory only)…";
pub(super) const READING: &str = "Reading the selected file…";
pub(super) const PENDING: &str = "Waiting for a file selection…";
pub(super) const CANCELLED: &str = "No file was selected; no tab was added.";
pub(super) const DISK_NOTICE: &str = "Opened from the original file. Saving writes back to this file after a safety check; use Save a copy to create a new file.";
pub(super) const CLEAN_BOUND: &str = "No unsaved changes (saved to file).";
pub(super) const DIRTY_BOUND: &str = "Unsaved changes — not saved to file.";
pub(super) const SAVE_DISABLED: &str = "Save (disabled)";
pub(super) const SAVE_ENABLED: &str = "Save";
pub(super) const BOUND_CLEAN_REASON: &str = "No unsaved changes.";
pub(super) const DOCUMENT_SOURCE: &str = "Document source";
pub(super) const TICKET_EXHAUSTED: &str = "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.";
pub(super) const SEQUENCE_EXHAUSTED: &str =
    "Could not open a new file tab: the in-memory document sequence is exhausted.";
pub(super) const DIALOG_UNAVAILABLE: &str = "The file dialog is unavailable; no tab was added.";
pub(super) const PATH_INVALID: &str =
    "The selected path cannot be used as a Markdown file; no tab was opened.";
pub(super) const EXTENSION: &str =
    "The selected file is not a .md or .mdx file; no tab was opened.";
pub(super) const TOO_LARGE: &str =
    "The selected file is larger than the 8 MiB open limit; no tab was opened.";
pub(super) const INVALID_TEXT: &str =
    "The selected file is not valid UTF-8 text; no tab was opened.";
pub(super) const MISSING: &str = "The selected file no longer exists; no tab was opened.";
pub(super) const UNSAFE: &str =
    "The selected path is not a safe regular file; it was not opened and no tab was added.";
pub(super) const UNSAFE_PATH: &str =
    "The selected path contains a symlink; it was not followed and no tab was opened.";
pub(super) const PARENT_MISSING: &str =
    "The selected file's folder no longer exists; no tab was opened.";
pub(super) const PARENT_NOT_DIR: &str =
    "The selected file's parent is not a directory; no tab was opened.";
pub(super) const PERMISSION: &str =
    "The selected file could not be read: permission denied; no tab was opened.";
pub(super) const UNSUPPORTED: &str = "This system cannot safely open the selected file; no fallback was attempted and no tab was opened.";
pub(super) const CHANGED: &str =
    "The selected file changed while it was being read; no tab was opened. Reopen it to try again.";
pub(super) const FAILED: &str = "The selected file could not be read; no tab was opened.";
pub(super) const BUSY: &str = "Another file operation is still finishing; no tab was opened.";
pub(super) const FORMAT_CONFLICT: &str =
    "The selected file is already open as a different Markdown format; no tab was added.";
pub(super) const WORKER_PANIC: &str =
    "The file open worker stopped unexpectedly; no tab was added.";
pub(super) const PREFLIGHT_UNSAFE: &str = "The saved path is not a safe single-link regular file; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const SAVE_CHANGED: &str = "The file or its folder changed on disk since it was last saved; nothing was overwritten. Use Save a copy to keep your version.";
pub(super) const SAVE_MISSING: &str = "The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const SAVE_PARENT_MISSING: &str = "The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const SAVE_PARENT_NOT_DIR: &str = "The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to create a new file.";
pub(super) const SAVE_UNSAFE_PATH: &str = "The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.";
pub(super) const SAVE_PERMISSION: &str = "The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const SAVE_UNSUPPORTED: &str = "Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const SAVE_OS_ERROR: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const SAVE_CANCELLED: &str =
    "Saving was cancelled before the file was replaced; nothing was overwritten.";
pub(super) const REPLACE_UNAVAILABLE: &str = "Safe replacement is not supported for this file or filesystem; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_PERMISSION: &str = "The saved file or its folder could not be written: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const REPLACE_SAVED: &str = "Saved to the file.";

#[derive(Clone)]
pub(super) enum ReadStep {
    Immediate(SelectedFileReadOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: SelectedFileReadOutcome,
    },
    Panic,
}

pub(super) struct ReadCall {
    pub(super) target: OsString,
    pub(super) attempt: u64,
    pub(super) cancel: CancelFlag,
}

struct ReadState {
    script: Mutex<VecDeque<ReadStep>>,
    calls: Mutex<Vec<ReadCall>>,
    ready: Condvar,
    completed: Mutex<usize>,
    finished: Condvar,
}

#[derive(Clone)]
pub(super) struct FakeReadPort {
    state: Arc<ReadState>,
}

impl FakeReadPort {
    pub(super) fn new(steps: Vec<ReadStep>) -> Self {
        Self {
            state: Arc::new(ReadState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
                completed: Mutex::new(0),
                finished: Condvar::new(),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<ReadCall> {
        self.state
            .calls
            .lock()
            .expect("read calls lock")
            .iter()
            .map(|call| ReadCall {
                target: call.target.clone(),
                attempt: call.attempt,
                cancel: call.cancel.clone(),
            })
            .collect()
    }

    pub(super) fn call_count(&self) -> usize {
        self.state.calls.lock().expect("read calls lock").len()
    }

    pub(super) fn wait_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut calls = self.state.calls.lock().expect("read calls lock");
        while calls.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(calls, left)
                .expect("read calls wait");
            calls = guard;
            if result.timed_out() && calls.len() < expected {
                return false;
            }
        }
        true
    }

    pub(super) fn wait_completed(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut completed = self.state.completed.lock().expect("completed lock");
        while *completed < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .finished
                .wait_timeout(completed, left)
                .expect("completed wait");
            completed = guard;
            if result.timed_out() && *completed < expected {
                return false;
            }
        }
        true
    }
}

impl SelectedFileReadPort for FakeReadPort {
    fn read_existing_file(
        &self,
        request: &SelectedFileReadRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileReadOutcome {
        self.state
            .calls
            .lock()
            .expect("read calls lock")
            .push(ReadCall {
                target: request.target().as_os_str().to_os_string(),
                attempt: request.attempt(),
                cancel: cancel.clone(),
            });
        self.state.ready.notify_all();
        let step = self
            .state
            .script
            .lock()
            .expect("read script lock")
            .pop_front()
            .expect("scripted read step");
        let outcome = match step {
            ReadStep::Immediate(outcome) => outcome,
            ReadStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
            ReadStep::Panic => panic!("scripted disk read worker panic"),
        };
        *self.state.completed.lock().expect("completed lock") += 1;
        self.state.finished.notify_all();
        outcome
    }
}

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

pub(super) fn unique_dir() -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-app-disk-open");
    std::fs::create_dir_all(&base).expect("fixture dir");
    let base = std::fs::canonicalize(base).expect("canonical fixture dir");
    let id = NEXT_FIXTURE.fetch_add(1, Ordering::SeqCst);
    let dir = base.join(format!("case-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("case dir");
    dir
}

pub(super) fn fixture_file(dir: &Path, name: &str, bytes: &[u8]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write fixture");
    path.to_str().expect("utf8 fixture path").to_owned()
}

pub(super) fn snapshot_of(path: &str) -> SelectedFileReadSnapshot {
    let target = SelectedFileTarget::new(OsString::from(path)).expect("fixture target");
    let request = SelectedFileReadRequest::new(target, 1).expect("fixture request");
    match LinuxSelectedFileReadPort::new().read_existing_file(&request, &CancelFlag::new()) {
        SelectedFileReadOutcome::Read(snapshot) => snapshot,
        other => panic!("real read port failed for fixture: {other:?}"),
    }
}

pub(super) fn fixture_snapshot(
    dir: &Path,
    name: &str,
    bytes: &[u8],
) -> (String, SelectedFileReadSnapshot) {
    let path = fixture_file(dir, name, bytes);
    let snapshot = snapshot_of(&path);
    (path, snapshot)
}

pub(super) fn read_outcome(path: &str) -> SelectedFileReadOutcome {
    let target = SelectedFileTarget::new(OsString::from(path)).expect("target");
    let request = SelectedFileReadRequest::new(target, 1).expect("request");
    LinuxSelectedFileReadPort::new().read_existing_file(&request, &CancelFlag::new())
}

pub(super) struct AppParts {
    pub(super) app: Headless,
    pub(super) read: FakeReadPort,
    pub(super) selected: FakePort,
    pub(super) existing: FakeExistingPort,
    pub(super) replace: FakeReplacePort,
}

pub(super) fn start_disk_app(
    read_steps: Vec<ReadStep>,
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
    ticket_seed: Option<u64>,
    note_seed: Option<(u64, u64)>,
) -> Result<AppParts, String> {
    start_disk_app_with_replace(
        read_steps,
        selected_steps,
        existing_steps,
        Vec::new(),
        ticket_seed,
        note_seed,
    )
}

pub(super) fn start_disk_app_with_replace(
    read_steps: Vec<ReadStep>,
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
    ticket_seed: Option<u64>,
    note_seed: Option<(u64, u64)>,
) -> Result<AppParts, String> {
    let read = FakeReadPort::new(read_steps);
    let selected = FakePort::new(selected_steps);
    let existing = FakeExistingPort::new(existing_steps);
    let replace = FakeReplacePort::new(replace_steps);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(selected.clone()))
        .with_existing_file_port(Arc::new(existing.clone()))
        .with_existing_file_replace_port(Arc::new(replace.clone()))
        .with_selected_file_read_port(Arc::new(read.clone()))
        .with_history_access(crate::history_fixture::fake_history());
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    if let Some((documents, displays)) = note_seed {
        props = props.with_note_sequence_seed(documents, displays);
    }
    let app = start_with_props(props)?;
    Ok(AppParts {
        app,
        read,
        selected,
        existing,
        replace,
    })
}

pub(super) fn start_real_disk_app(path: &str) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_read_port(Arc::new(LinuxSelectedFileReadPort::new()))
        .with_existing_file_port(Arc::new(nekooffice_platform::LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(
            nekooffice_platform::LinuxExistingFileReplacePort::new(),
        ))
        .with_history_access(crate::history_fixture::fake_history());
    let mut app = start_with_props(props)?;
    app.on_pick_paths(vec![PathBuf::from(path)])?;
    Ok(app)
}

pub(super) fn choose_paths(app: &mut Headless, paths: Vec<&str>) -> Result<(), String> {
    app.on_pick_paths(paths.into_iter().map(PathBuf::from).collect())
}

pub(super) fn click_disk_open(app: &mut Headless, path: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    choose_paths(app, vec![path])?;
    app.press("id:note-home-open-disk-file")?;
    Ok(())
}

pub(super) fn open_disk(app: &mut Headless, path: &str) -> Result<(), String> {
    click_disk_open(app, path)?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

pub(super) fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(text))
}

pub(super) fn replace_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.clear("id:note-editor")?;
    paste(app, text)
}

pub(super) fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.size.width.0 > 0.0
            && bounds.size.height.0 > 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must have nonzero bounds inside 960x640: {bounds:?}"
    );
    Ok(())
}
