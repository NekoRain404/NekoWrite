use super::*;
use crate::note::{CapturedSave, NoteKind, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use nekooffice_docs::OpenId;
use nekooffice_platform::{CancelFlag, SelectedFileWriteOutcome};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingPort {
    calls: Arc<AtomicUsize>,
}

impl SelectedFilePort for CountingPort {
    fn write_new_file(
        &self,
        _request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        SelectedFileWriteOutcome::Created
    }
}

#[component]
fn DialogStateProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let port: Arc<dyn SelectedFilePort> = Arc::new(CountingPort {
        calls: Arc::clone(&calls),
    });
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        crate::note::NoteFilePorts::new(
            port,
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("md");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let display = note
        .session
        .with(|session| session.tab_display(open))
        .unwrap_or(0);
    note.open_ticket.set(1);
    note.save_ticket.set(Some(1));
    note.save_phase.set(SavePhase::DialogPending);
    note.save_context.with(|slot| {
        *slot = Some(SaveContext {
            ticket: 1,
            display,
            captured,
            target: None,
            invalidated: false,
        })
    });
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "changed"))
        .expect("edit");
    note.sync();
    note.finish_first_save_dialog(1, Ok(Some(PathBuf::from("/tmp/nko/probe.md"))));
    let result = note.save_phase.get_untracked() == SavePhase::Result;
    let state_changed = note.save_error.get_untracked() == Some(SAVE_STATE_CHANGED_TEXT.to_owned());
    let targetless = note
        .view
        .get_untracked()
        .active_doc
        .is_some_and(|doc| !doc.target_bound);
    let writes = calls.load(Ordering::SeqCst);
    let summary = format!("{result}|{state_changed}|{targetless}|{writes}");
    nsh_core::element::desktop::window()
        .id("save-dialog-probe")
        .title("Save dialog probe")
        .content(move || text(summary.clone()).test_id("save-dialog-probe"))
}

#[test]
fn dialog_state_change_returns_state_changed_with_zero_writes() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<DialogStateProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:save-dialog-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:save-dialog-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|0");
    Ok(())
}

fn probe_app(probe: fn() -> nsh_core::element::Root) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(probe())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:save-dialog-probe")?;
    Ok(app)
}

fn probe_summary(app: &Headless) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some("id:save-dialog-probe"))?
        .expect("probe node")
        .name)
}

fn dialog_note(port: Arc<dyn SelectedFilePort>) -> (NoteUi, OpenId, u64, CapturedSave) {
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        crate::note::NoteFilePorts::new(
            port,
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("md");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let display = note
        .session
        .with(|session| session.tab_display(open))
        .unwrap_or(0);
    (note, open, display, captured)
}

fn set_dialog_pending(note: NoteUi, display: u64, captured: CapturedSave) {
    note.open_ticket.set(1);
    note.save_ticket.set(Some(1));
    note.save_phase.set(SavePhase::DialogPending);
    note.save_context.with(|slot| {
        *slot = Some(SaveContext {
            ticket: 1,
            display,
            captured,
            target: None,
            invalidated: false,
        })
    });
}

#[component]
fn DialogCloseInvalidatedProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let port: Arc<dyn SelectedFilePort> = Arc::new(CountingPort {
        calls: Arc::clone(&calls),
    });
    let (note, _open, display, captured) = dialog_note(port);
    note.sync();
    set_dialog_pending(note, display, captured);
    let blocked = note.save_close_blocked();
    let pending_preserved = note.save_phase.get_untracked() == SavePhase::DialogPending
        && note.save_ticket.get_untracked() == Some(1)
        && note.close_blocked.get_untracked() == Some(CLOSE_SAVE_PENDING.to_owned());
    note.finish_first_save_dialog(1, Ok(Some(PathBuf::from("/tmp/nko/probe.md"))));
    let result = note.save_phase.get_untracked() == SavePhase::Result;
    let state_changed = note.save_error.get_untracked() == Some(SAVE_STATE_CHANGED_TEXT.to_owned());
    let targetless = note
        .view
        .get_untracked()
        .active_doc
        .is_some_and(|doc| !doc.target_bound);
    note.clear_save_result();
    let cleared = note.save_phase.get_untracked() == SavePhase::Idle
        && note.save_context.with(|slot| slot.is_none())
        && note.save_ticket.get_untracked().is_none();
    let writes = calls.load(Ordering::SeqCst);
    let summary = format!(
        "{blocked}|{pending_preserved}|{result}|{state_changed}|{targetless}|{cleared}|{writes}"
    );
    nsh_core::element::desktop::window()
        .id("save-dialog-probe")
        .title("Save dialog probe")
        .content(move || text(summary.clone()).test_id("save-dialog-probe"))
}

#[component]
fn DialogClearPendingProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let port: Arc<dyn SelectedFilePort> = Arc::new(CountingPort {
        calls: Arc::clone(&calls),
    });
    let (note, _open, display, captured) = dialog_note(port);
    note.sync();
    set_dialog_pending(note, display, captured);
    note.save_status.set(Some("pending status".to_owned()));
    note.clear_save_result();
    let kept = note.save_phase.get_untracked() == SavePhase::DialogPending
        && note.save_ticket.get_untracked() == Some(1)
        && note.save_context.with(|slot| slot.is_some())
        && note.save_status.get_untracked().as_deref() == Some("pending status");
    note.finish_first_save_dialog(1, Ok(None));
    let result = note.save_phase.get_untracked() == SavePhase::Result;
    let canc = note
        .save_status
        .get_untracked()
        .is_some_and(|status| status == "Save cancelled; no file was written.");
    let writes = calls.load(Ordering::SeqCst);
    let summary = format!("{kept}|{result}|{canc}|{writes}");
    nsh_core::element::desktop::window()
        .id("save-dialog-probe")
        .title("Save dialog probe")
        .content(move || text(summary.clone()).test_id("save-dialog-probe"))
}

#[component]
fn DialogGuardsProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let port: Arc<dyn SelectedFilePort> = Arc::new(CountingPort {
        calls: Arc::clone(&calls),
    });
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        crate::note::NoteFilePorts::new(
            port,
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let first = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("first");
    let second = note
        .session
        .with(|session| session.new_note(NoteKind::Mdx))
        .expect("second");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let display = note
        .session
        .with(|session| session.tab_display(second))
        .unwrap_or(0);
    note.sync();
    set_dialog_pending(note, display, captured);

    note.activate_tab(first);
    let active_kept = note.session.with(|session| session.active())
        == nekooffice_docs::ActiveView::Document(second);
    note.navigate_page(nekooffice_docs::Page::Home);
    let navigation_kept = note.session.with(|session| session.active())
        == nekooffice_docs::ActiveView::Document(second);
    note.new_note(NoteKind::Mdx);
    let tabs_kept = note.view.get_untracked().tabs.len() == 2;
    note.begin_open_pick();
    let open_kept = !note.open_pending.get_untracked();
    note.begin_save_copy();
    let copy_kept = note.save_copy_phase.get_untracked()
        == crate::note::save_copy::SaveCopyPhase::Idle
        && note.save_copy_context.with(|slot| slot.is_none());
    note.begin_rename();
    let rename_kept = note.rename_open.get_untracked().is_none();
    let home_disabled = note.home_actions_disabled();
    let save_reason =
        note.save_disabled_reason_untracked() == Some("A save is already in progress.");
    let before_dialog = note.save_phase.get_untracked() == SavePhase::DialogPending
        && note.save_ticket.get_untracked() == Some(1);
    let writes = calls.load(Ordering::SeqCst);
    let summary = format!(
        "{active_kept}|{navigation_kept}|{tabs_kept}|{open_kept}|{copy_kept}|{rename_kept}|{home_disabled}|{save_reason}|{before_dialog}|{writes}"
    );
    nsh_core::element::desktop::window()
        .id("save-dialog-probe")
        .title("Save dialog probe")
        .content(move || text(summary.clone()).test_id("save-dialog-probe"))
}

#[test]
fn blocked_close_during_dialog_invalidates_late_answer_with_zero_writes() -> Result<(), String> {
    let app = probe_app(Root::of::<DialogCloseInvalidatedProbe>)?;
    assert_eq!(probe_summary(&app)?, "true|true|true|true|true|true|0");
    Ok(())
}

#[test]
fn clear_save_result_keeps_pending_dialog_context_and_answer() -> Result<(), String> {
    let app = probe_app(Root::of::<DialogClearPendingProbe>)?;
    assert_eq!(probe_summary(&app)?, "true|true|true|0");
    Ok(())
}

#[test]
fn dialog_pending_blocks_switch_navigation_new_open_copy_rename_and_shows_guards()
-> Result<(), String> {
    let app = probe_app(Root::of::<DialogGuardsProbe>)?;
    assert_eq!(
        probe_summary(&app)?,
        "true|true|true|true|true|true|true|true|true|0"
    );
    Ok(())
}

use crate::note::note_save::state::{
    SAVE_CANCELLED_PREPUBLISH_TEXT, SAVE_TARGET_EXISTS_TEXT, SAVE_UNKNOWN_TEXT, SAVED_STATUS,
};
use nekooffice_platform::{CreatedFileBaseline, LinuxSelectedFilePort};

fn flow_baseline() -> CreatedFileBaseline {
    static BASE: std::sync::OnceLock<CreatedFileBaseline> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let target = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target");
        let dir = std::fs::canonicalize(target)
            .unwrap_or_else(|_| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")))
            .join("nko-app-baseline-flow");
        std::fs::create_dir_all(&dir).expect("baseline dir");
        let path = dir.join(format!("baseline-flow-{}.md", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
        let request =
            SelectedFileWriteRequest::new(target, b"baseline".to_vec(), 1).expect("request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let baseline = creation
            .created_baseline()
            .expect("created baseline")
            .clone();
        let _ = std::fs::remove_file(&path);
        baseline
    })
    .clone()
}

fn first_save_worker_setup() -> (
    NoteUi,
    OpenId,
    SelectedFileTarget,
    nekooffice_docs::SaveTargetId,
) {
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        crate::note::NoteFilePorts::new(
            crate::startup_migration::unavailable_selected_file_port(),
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("md");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "body"))
        .expect("edit");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let display = note
        .session
        .with(|session| session.tab_display(open))
        .unwrap_or(0);
    let target_id = first_save_target_id(1);
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("expected first-save ticket");
    };
    let target = SelectedFileTarget::new("/tmp/nko/probe.md").expect("target");
    note.open_ticket.set(1);
    note.save_ticket.set(Some(1));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.save_context.with(|slot| {
        *slot = Some(SaveContext {
            ticket: 1,
            display,
            captured,
            target: Some(target.clone()),
            invalidated: false,
        })
    });
    note.save_docs_ticket.with(|slot| *slot = Some(ticket));
    (note, open, target, target_id)
}

fn first_outcome_summary(creation: SelectedFileCreation, expected_error: &str) -> String {
    let (note, open, target, target_id) = first_save_worker_setup();
    note.finish_first_save_worker(1, Ok((1, creation)));
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let view = note.view.get_untracked().active_doc.expect("active");
    let bound_match = bound
        .as_ref()
        .is_some_and(|bound| bound.target_id == target_id && bound.target == target);
    let baseline_none = bound.as_ref().is_some_and(|bound| bound.baseline.is_none());
    let baseline_some = bound.as_ref().is_some_and(|bound| bound.baseline.is_some());
    let bound_none = bound.is_none();
    let error_ok = note.save_error.get_untracked().as_deref() == Some(expected_error);
    let status_ok = note.save_status.get_untracked().is_none();
    format!(
        "{bound_match}|{baseline_none}|{baseline_some}|{bound_none}|{}|{}|{}|{}|{}|{}|{}|{error_ok}|{status_ok}",
        view.target_bound,
        view.baseline_available,
        view.reconciling,
        snap.target.is_some(),
        snap.reconciling,
        snap.dirty,
        snap.saving
    )
}

fn first_retry_success_summary() -> String {
    let (note, open, target, _target_id) = first_save_worker_setup();
    note.finish_first_save_worker(
        1,
        Ok((
            1,
            SelectedFileCreation::not_created(SelectedFileWriteOutcome::TargetExists),
        )),
    );
    let failed_clean = note
        .session
        .with(|session| {
            session
                .tabs
                .get(&open)
                .and_then(|tab| tab.bound_target.clone())
        })
        .is_none()
        && note
            .session
            .with(|session| session.workspace.snapshot(open))
            .is_some_and(|snap| snap.target.is_none() && !snap.reconciling && snap.dirty);
    note.clear_save_result();
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("recapture");
    let display = note
        .session
        .with(|session| session.tab_display(open))
        .unwrap_or(0);
    let target_id = first_save_target_id(2);
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("expected second ticket");
    };
    note.open_ticket.set(2);
    note.save_ticket.set(Some(2));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.save_context.with(|slot| {
        *slot = Some(SaveContext {
            ticket: 2,
            display,
            captured,
            target: Some(target.clone()),
            invalidated: false,
        })
    });
    note.save_docs_ticket.with(|slot| *slot = Some(ticket));
    note.finish_first_save_worker(2, Ok((2, SelectedFileCreation::created(flow_baseline()))));
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let view = note.view.get_untracked().active_doc.expect("active");
    let bound_ok = bound.as_ref().is_some_and(|bound| {
        bound.target_id == target_id && bound.target == target && bound.baseline.is_some()
    });
    let status_ok = note.save_status.get_untracked().as_deref() == Some(SAVED_STATUS);
    let error_ok = note.save_error.get_untracked().is_none();
    format!(
        "{failed_clean}|{bound_ok}|{}|{}|{}|{}|{}|{status_ok}|{error_ok}",
        view.target_bound,
        view.baseline_available,
        view.reconciling,
        snap.target.is_some(),
        snap.reconciling
    )
}

#[component]
fn FirstSaveBaselineStateProbe() -> impl IntoElement {
    let unknown = first_outcome_summary(
        SelectedFileCreation::not_created(SelectedFileWriteOutcome::Unconfirmed),
        SAVE_UNKNOWN_TEXT,
    );
    let failed = first_outcome_summary(
        SelectedFileCreation::not_created(SelectedFileWriteOutcome::TargetExists),
        SAVE_TARGET_EXISTS_TEXT,
    );
    let cancelled = first_outcome_summary(
        SelectedFileCreation::not_created(SelectedFileWriteOutcome::Cancelled),
        SAVE_CANCELLED_PREPUBLISH_TEXT,
    );
    let retry = first_retry_success_summary();
    let summary = format!("{unknown};{failed};{cancelled};{retry}");
    nsh_core::element::desktop::window()
        .id("first-baseline-probe")
        .title("First baseline probe")
        .content(move || text(summary.clone()).test_id("first-baseline-probe"))
}

#[test]
fn first_save_baseline_is_stored_only_on_saved_and_rebound_after_retry() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<FirstSaveBaselineStateProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:first-baseline-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:first-baseline-probe"))?
        .expect("probe node");
    let unknown = "true|true|false|false|true|false|true|true|true|true|false|true|true";
    let failed = "false|false|false|true|false|false|false|false|false|true|false|true|true";
    let cancelled = "false|false|false|true|false|false|false|false|false|true|false|true|true";
    let retry = "true|true|true|true|false|true|false|true|true";
    assert_eq!(node.name, format!("{unknown};{failed};{cancelled};{retry}"));
    Ok(())
}
