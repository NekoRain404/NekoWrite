use super::*;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, LinuxSelectedFilePort, SelectedFileCreation, SelectedFilePort,
    SelectedFileTarget, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::file_dialog::FileRequest;
use nsh_core::picker::PickedFile;

#[path = "save_copy/errors.rs"]
mod errors;
#[path = "save_copy/lifecycle.rs"]
mod lifecycle;

pub(super) const VALID_PATH: &str = "/tmp/nko-save-copy-test/copy.md";
pub(super) const VALID_MDX_PATH: &str = "/tmp/nko-save-copy-test/copy.mdx";
const SAVE_COPY_LABEL: &str = "Save a copy to a new file…";
const PENDING_TEXT: &str = "Waiting for a new file path…";
const RUNNING_TEXT: &str = "Saving a copy…";
pub(super) const SUCCESS_TEXT: &str =
    "A copy was saved to the selected new file. This document and its save state were not changed.";
const CANCEL_STATUS: &str = "Save copy cancelled; no file was written.";
const DIALOG_ERROR: &str = "The save dialog is unavailable; no file was written.";
const DIRTY: &str = "Unsaved changes — memory only, not saved";
const CLEAN: &str = "No unsaved changes (memory only; not saved)";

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

    pub(super) fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    pub(super) fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.1 = true;
        self.ready.notify_all();
    }
}

pub(super) struct ReleaseOnDrop(pub(super) Arc<Gate>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[derive(Clone)]
pub(super) enum PortStep {
    Immediate(SelectedFileWriteOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: SelectedFileWriteOutcome,
    },
    Panic,
}

#[derive(Clone)]
pub(super) struct PortCall {
    pub(super) target: OsString,
    pub(super) bytes: Vec<u8>,
    pub(super) attempt: u64,
    pub(super) cancel: CancelFlag,
}

struct PortState {
    script: Mutex<VecDeque<PortStep>>,
    calls: Mutex<Vec<PortCall>>,
    ready: Condvar,
}

#[derive(Clone)]
pub(super) struct FakePort {
    state: Arc<PortState>,
}

impl FakePort {
    pub(super) fn new(steps: Vec<PortStep>) -> Self {
        Self {
            state: Arc::new(PortState {
                script: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        }
    }

    pub(super) fn calls(&self) -> Vec<PortCall> {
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

impl FakePort {
    fn next_outcome(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.state.calls.lock().expect("calls lock").push(PortCall {
            target: request.target().as_os_str().to_os_string(),
            bytes: request.bytes().to_vec(),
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
            .expect("scripted selected-file step");
        match step {
            PortStep::Immediate(outcome) => outcome,
            PortStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
            PortStep::Panic => panic!("scripted selected-file worker panic"),
        }
    }
}

impl SelectedFilePort for FakePort {
    fn write_new_file(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.next_outcome(request, cancel)
    }

    fn write_new_file_with_baseline(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileCreation {
        match self.next_outcome(request, cancel) {
            SelectedFileWriteOutcome::Created => SelectedFileCreation::created(test_baseline()),
            other => SelectedFileCreation::not_created(other),
        }
    }
}

/// Mint one real opaque CreatedFileBaseline via the approved platform port
/// for fake-port tests; the temporary file is removed immediately.
pub(super) fn test_baseline() -> CreatedFileBaseline {
    static BASE: std::sync::OnceLock<CreatedFileBaseline> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-app-baseline");
        std::fs::create_dir_all(&dir).expect("baseline fixture dir");
        let path = dir.join(format!("baseline-{}.md", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let target =
            SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("baseline target");
        let request = SelectedFileWriteRequest::new(target, b"baseline".to_vec(), 1)
            .expect("baseline request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let baseline = creation
            .created_baseline()
            .expect("real port must return a created baseline")
            .clone();
        let _ = std::fs::remove_file(&path);
        baseline
    })
    .clone()
}

pub(super) fn start_save_app(
    port: Arc<dyn SelectedFilePort>,
    ticket_seed: Option<u64>,
    note_seed: Option<(u64, u64)>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(port);
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    if let Some((documents, displays)) = note_seed {
        props = props.with_note_sequence_seed(documents, displays);
    }
    start_with_props(props)
}

pub(super) fn fake_app(steps: Vec<PortStep>) -> Result<(Headless, FakePort), String> {
    let fake = FakePort::new(steps);
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let app = start_save_app(port, None, None)?;
    Ok((app, fake))
}

pub(super) fn save_to(app: &mut Headless, path: &str) -> Result<(), String> {
    app.on_pick_save_path(Some(PathBuf::from(path)))?;
    Ok(())
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

pub(super) fn open_copy(app: &mut Headless, name: &str, raw: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![PickedFile::new(
        name,
        "text/markdown",
        ImageData::new(raw.as_bytes().to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

pub(super) fn wait_status(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-save-copy-status")?;
    wait_text(app, "id:note-save-copy-status", expected)?;
    assert!(!present(app, "id:note-save-copy-error")?);
    assert!(!present(app, "id:note-save-copy-pending")?);
    assert!(!present(app, "id:note-save-copy-running")?);
    Ok(())
}

fn wait_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-save-copy-error")?;
    wait_text(app, "id:note-save-copy-error", expected)?;
    assert!(!present(app, "id:note-save-copy-status")?);
    assert!(!present(app, "id:note-save-copy-pending")?);
    assert!(!present(app, "id:note-save-copy-running")?);
    Ok(())
}

fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    assert!(
        layout.bounds.size.width.0 > 0.0 && layout.bounds.size.height.0 > 0.0,
        "{selector} must have nonzero bounds: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must stay inside 960x640: {bounds:?}"
    );
    Ok(())
}

#[test]
fn save_copy_button_is_only_on_the_active_document_panel() -> Result<(), String> {
    let (mut app, _fake) = fake_app(Vec::new())?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-save-copy")?);
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-save-copy"), SAVE_COPY_LABEL);
    assert!(app.screen().enabled("id:note-save-copy")?);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-save-copy")?);
    Ok(())
}

#[test]
fn save_dialog_request_has_frozen_title_button_name_and_filter() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;

    let requests: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].title.as_deref(), Some("Save a copy"));
    assert_eq!(requests[0].button_label.as_deref(), Some("Save a copy"));
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(requests[0].filters.len(), 1);
    assert_eq!(requests[0].filters[0].name, "Markdown");
    assert_eq!(requests[0].filters[0].extensions, vec!["md", "mdx"]);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    save_to(&mut app, VALID_MDX_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    let requests: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].file_name.as_deref(), Some("Untitled.mdx"));
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn success_writes_exact_assembled_bytes_and_preserves_tab_state() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    let raw = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
    open_copy(&mut app, "source.md", raw)?;
    app.clear("id:note-editor")?;
    paste(&mut app, "new body")?;
    let revision = view_text(&app, "id:note-revision");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);

    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, OsString::from(VALID_PATH));
    assert_eq!(
        calls[0].bytes,
        "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nnew body".as_bytes()
    );
    assert!(calls[0].attempt > 0);
    assert!(!calls[0].cancel.is_cancelled());
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    Ok(())
}

#[test]
fn dialog_cancel_and_unavailable_dialog_use_exact_copy_with_zero_writes() -> Result<(), String> {
    let (mut cancel_app, cancel_fake) = fake_app(Vec::new())?;
    new_note(&mut cancel_app, false)?;
    cancel_app.on_pick_save_path(None)?;
    cancel_app.press("id:note-save-copy")?;
    wait_status(&mut cancel_app, CANCEL_STATUS)?;
    assert_eq!(cancel_fake.call_count(), 0);
    assert_eq!(view_text(&cancel_app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&cancel_app, "id:note-dirty-status"), CLEAN);

    let (mut failed_app, failed_fake) = fake_app(Vec::new())?;
    new_note(&mut failed_app, false)?;
    failed_app.press("id:note-save-copy")?;
    wait_error(&mut failed_app, DIALOG_ERROR)?;
    assert_eq!(failed_fake.call_count(), 0);
    assert!(failed_app.screen().file_requests().is_empty());
    assert_eq!(view_text(&failed_app, "id:note-revision"), "Revision 0");
    Ok(())
}

#[test]
fn editing_while_worker_runs_still_writes_the_captured_old_bytes() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "old")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert_eq!(view_text(&app, "id:note-save-copy-running"), RUNNING_TEXT);
    assert!(!present(&app, "id:note-save-copy-pending")?);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    let before = fake.calls()[0].bytes.clone();
    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "old!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert!(present(&app, "id:note-save-copy-running")?);
    gate.release();
    wait_status(&mut app, SUCCESS_TEXT)?;
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].bytes, before);
    assert_eq!(before, b"old");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn ime_pending_and_prompt_block_save_copy_with_zero_dialog_and_writes() -> Result<(), String> {
    let (mut ime, ime_fake) = fake_app(Vec::new())?;
    new_note(&mut ime, false)?;
    ime.compose("id:note-editor", "ni")?;
    ime.press("id:note-save-copy")?;
    wait_error(
        &mut ime,
        "Finish (Enter) or cancel (Esc) the input method composition first.",
    )?;
    assert_eq!(ime_fake.call_count(), 0);
    assert!(ime.screen().file_requests().is_empty());
    assert_eq!(view_text(&ime, "id:note-revision"), "Revision 0");
    assert!(present(&ime, "id:note-dirty-status")?);
    ime.compose("id:note-editor", "")?;
    assert_eq!(view_text(&ime, "id:note-dirty-status"), CLEAN);

    let (mut prompt, prompt_fake) = fake_app(Vec::new())?;
    new_note(&mut prompt, false)?;
    paste(&mut prompt, "draft")?;
    prompt.press("id:note-tab-close-1")?;
    prompt.wait_for("id:note-close-prompt")?;
    for selector in [
        "id:note-save-copy",
        "id:note-save-copy-pending",
        "id:note-save-copy-running",
        "id:note-save-copy-status",
        "id:note-save-copy-error",
    ] {
        assert!(
            !present(&prompt, selector)?,
            "{selector} hidden with prompt"
        );
    }
    assert!(present(&prompt, "id:note-close-save-copy")?);
    assert_eq!(
        view_text(&prompt, "id:note-close-save-copy"),
        "Save a copy…"
    );
    assert!(prompt.screen().file_requests().is_empty());
    assert_eq!(prompt_fake.call_count(), 0);
    assert!(present(&prompt, "id:note-close-prompt")?);
    assert!(!present(&prompt, "id:note-save-copy-status")?);
    assert!(!present(&prompt, "id:note-save-copy-error")?);
    assert!(!present(&prompt, "id:note-close-save-copy-status")?);
    assert!(!present(&prompt, "id:note-close-save-copy-error")?);
    prompt.press("id:note-close-cancel")?;
    prompt.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&prompt, "id:note-save-copy")?);
    assert!(!present(&prompt, "id:note-close-save-copy")?);
    Ok(())
}

#[test]
fn save_copy_controls_stay_reachable_at_960x640() -> Result<(), String> {
    let (mut app, _fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    paste(&mut app, "layout")?;
    assert_visible_layout(&app, "id:note-save-copy")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    assert_visible_layout(&app, "id:note-save-copy-status")?;
    assert_visible_layout(&app, "id:note-editor")?;
    assert_visible_layout(&app, "id:note-memory-source")?;
    Ok(())
}

#[test]
fn capture_active_copy_uses_docs_format_and_requires_active_document() {
    use nekooffice_app::note::{NoteError, NoteKind, NoteSeed, NoteSession};
    let mut session = NoteSession::new(NoteSeed::default());
    assert_eq!(
        session.capture_active_copy(),
        Err(NoteError::NoActiveDocument)
    );
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "body")
        .expect("edit");
    let captured = session.capture_active_copy().expect("capture md");
    assert_eq!(captured.open, open);
    assert_eq!(captured.kind, NoteKind::Md);
    assert_eq!(captured.bytes, b"body");

    let mdx = session
        .open_source(NoteKind::Mdx, "file.mdx", "---\r\ntitle: x\r\n---\r\nbody")
        .expect("mdx");
    let captured = session.capture_active_copy().expect("capture mdx");
    assert_eq!(captured.open, mdx);
    assert_eq!(captured.kind, NoteKind::Mdx);
    assert_eq!(captured.bytes, b"---\r\ntitle: x\r\n---\r\nbody");
    session
        .show_page(nekooffice_docs::Page::Home)
        .expect("home");
    assert_eq!(
        session.capture_active_copy(),
        Err(NoteError::NoActiveDocument)
    );
}
