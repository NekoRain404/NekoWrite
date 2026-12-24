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
        port,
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
        port,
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
        port,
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
