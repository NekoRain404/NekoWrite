//! Direct state guards for TeX copy stale answers, close invalidation and
//! shared pending gates.

use super::*;
use crate::note::note_session_tex_copy::CapturedTexCopy;
use crate::note::save_copy::SaveCopyPhase;
use crate::note::tex_copy::TexCopyPhase;
use crate::note::{CLOSE_SAVE_PENDING, NoteFilePorts, NoteKind, NoteSeed};
use crate::route::HOME_ROUTE_ID;
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    SelectedFileCreation, SelectedFilePort, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn note(port: Arc<dyn SelectedFilePort>) -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(
            port,
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

struct CountingPort(Arc<AtomicUsize>);

impl SelectedFilePort for CountingPort {
    fn write_new_file(
        &self,
        _: &SelectedFileWriteRequest,
        _: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.0.fetch_add(1, Ordering::SeqCst);
        SelectedFileWriteOutcome::Failed
    }

    fn write_new_file_with_baseline(
        &self,
        _: &SelectedFileWriteRequest,
        _: &CancelFlag,
    ) -> SelectedFileCreation {
        self.0.fetch_add(1, Ordering::SeqCst);
        SelectedFileCreation::not_created(SelectedFileWriteOutcome::Failed)
    }
}

fn capture(note: &NoteUi) -> CapturedTexCopy {
    note.session
        .with(|session| session.capture_active_tex_copy())
        .expect("capture")
}

#[component]
fn CopyGuardProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    note.sync();
    let captured = capture(&note);
    note.open_ticket.set(7);
    let ui = note.tex_copy.with(|ui| *ui);
    ui.start_dialog(7, captured);

    note.finish_tex_copy_dialog(6, Ok(Some(PathBuf::from("/tmp/stale.tex"))));
    let stale_ok = note.tex_copy.with(|ui| {
        ui.phase.get_untracked() == TexCopyPhase::DialogPending
            && ui.ticket.get_untracked() == Some(7)
            && ui
                .context
                .with(|slot| slot.as_ref().is_some_and(|context| context.ticket == 7))
    });

    let blocked = note.save_close_blocked();
    let marked = note.tex_copy.with(|ui| {
        ui.context
            .with(|slot| slot.as_ref().is_some_and(|context| context.invalidated))
    });
    note.finish_tex_copy_dialog(7, Ok(Some(PathBuf::from("/tmp/invalidated.tex"))));
    let invalidated_ok = note.tex_copy.with(|ui| {
        ui.phase.get_untracked() == TexCopyPhase::Result
            && ui.error.get_untracked() == Some(MessageId::TexCopyNotStarted)
            && ui.ticket.get_untracked().is_none()
            && ui.context.with(|slot| slot.is_none())
    }) && note.close_blocked.get_untracked().as_deref()
        != Some(CLOSE_SAVE_PENDING)
        && calls.load(Ordering::SeqCst) == 0;

    let captured2 = capture(&note);
    note.open_ticket.set(8);
    let ui = note.tex_copy.with(|ui| *ui);
    ui.start_dialog(8, captured2);
    note.clear_save_result();
    let clear_preserves = note.tex_copy.with(|ui| {
        ui.phase.get_untracked() == TexCopyPhase::DialogPending
            && ui.ticket.get_untracked() == Some(8)
            && ui
                .context
                .with(|slot| slot.as_ref().is_some_and(|context| context.ticket == 8))
    });
    note.finish_tex_copy_dialog(8, Ok(None));

    let before = note.open_ticket.get_untracked();
    note.history_restore_pending.set(true);
    let history_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let history_no_start = note.open_ticket.get_untracked() == before;
    note.history_restore_pending.set(false);

    note.open_pending.set(true);
    let open_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let open_no_start = note.open_ticket.get_untracked() == before;
    note.open_pending.set(false);

    let before_note_copy = note.open_ticket.get_untracked();
    note.save_copy_phase.set(SaveCopyPhase::DialogPending);
    let note_copy_blocks = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let note_copy_blocks_no_start = note.open_ticket.get_untracked() == before_note_copy;
    note.save_copy_phase.set(SaveCopyPhase::Idle);

    let _note_tab = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    note.sync();
    let ui = note.tex_copy.with(|ui| *ui);
    ui.phase.set(TexCopyPhase::WorkerRunning);
    let note_copy_disabled = note.save_copy_button_disabled();
    note.begin_save_copy();
    let note_copy_no_start = note.save_copy_phase.get_untracked() == SaveCopyPhase::Idle
        && note.save_copy_ticket.get_untracked().is_none()
        && calls.load(Ordering::SeqCst) == 0;

    let summary = format!(
        "{stale_ok}|{blocked}|{marked}|{invalidated_ok}|{clear_preserves}|{history_blocked}|{history_no_start}|{open_blocked}|{open_no_start}|{note_copy_blocks}|{note_copy_blocks_no_start}|{note_copy_disabled}|{note_copy_no_start}"
    );
    nsh_core::element::desktop::window()
        .id("tex-copy-guard-probe")
        .title("TeX copy guard probe")
        .content(move || text(summary.clone()).test_id("tex-copy-guard-probe"))
}

fn read_probe(root: Root, id: &str) -> Result<String, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(root)
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for(id)?;
    Ok(app.screen().accessibility(Some(id))?.expect("probe").name)
}

#[test]
fn copy_guards_cover_stale_invalidated_clear_and_shared_blocks() -> Result<(), String> {
    let summary = read_probe(Root::of::<CopyGuardProbe>(), "id:tex-copy-guard-probe")?;
    assert_eq!(
        summary,
        "true|true|true|true|true|true|true|true|true|true|true|true|true"
    );
    Ok(())
}

fn missing_catalog_snapshot() -> crate::snapshot::LocaleSnapshot {
    use crate::snapshot::LocaleGeneration;
    use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, RawMessage};
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = nekooffice_localization::MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    crate::snapshot::LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        nekooffice_localization::LocalePreference::System,
        resolved,
    )
}

#[component]
fn MissingCatalogProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let snapshot = missing_catalog_snapshot();
    note.locale_snapshot.set(snapshot.clone());
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    note.sync();
    let captured = capture(&note);
    let available = note.tex_copy_available();
    let action = crate::selector::text_for(
        &snapshot,
        nekooffice_localization::Message::new(MessageId::TexCopyAction),
    );
    let pending = crate::selector::text_for(
        &snapshot,
        nekooffice_localization::Message::new(MessageId::TexCopyPending),
    );
    let running = crate::selector::text_for(
        &snapshot,
        nekooffice_localization::Message::new(MessageId::TexCopyRunning),
    );
    let saved = crate::selector::text_for(
        &snapshot,
        nekooffice_localization::Message::new(MessageId::TexCopySaved),
    );
    note.open_ticket.set(11);
    let ui = note.tex_copy.with(|ui| *ui);
    ui.start_dialog(11, captured);
    let pending_state = note.tex_copy_phase() == TexCopyPhase::DialogPending;
    note.finish_tex_copy_dialog(11, Ok(None));
    let status = note.tex_copy_status_text().unwrap_or_default();
    let error_none = note.tex_copy_error_text().is_none();
    let still_available = note.tex_copy_available();
    let summary = format!(
        "{available}|{pending_state}|{status}|{error_none}|{still_available}|{action}|{pending}|{running}|{saved}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-copy-missing-probe")
        .title("TeX copy missing catalog probe")
        .content(move || text(summary.clone()).test_id("tex-copy-missing-probe"))
}

#[test]
fn missing_catalog_keeps_copy_state_and_action_behavior() -> Result<(), String> {
    let summary = read_probe(
        Root::of::<MissingCatalogProbe>(),
        "id:tex-copy-missing-probe",
    )?;
    assert_eq!(
        summary,
        "true|true|[unavailable]|true|true|[unavailable]|[unavailable]|[unavailable]|[unavailable]|0"
    );
    Ok(())
}

use crate::note::note_file_lease::FileWorkerLease;
use crate::note::tex_copy::TexCopyFeedback;
use crate::note::tex_save::TexSaveControlState;
use crate::note::{SavePhase, TrashReservation};
use nekooffice_docs::Revision;

#[component]
fn CopyStateProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    note.sync();

    let captured = capture(&note);
    note.open_ticket.set(20);
    let ui = note.tex_copy.with(|ui| *ui);
    ui.start_dialog(20, captured);
    let state_dialog = note.tex_save_control_state() == TexSaveControlState::Pending;
    note.finish_tex_copy_dialog(20, Ok(None));
    let state_result = note.tex_save_control_state() == TexSaveControlState::Available;
    let result_not_pending = note.tex_save_control_state() != TexSaveControlState::Pending;

    let captured2 = capture(&note);
    note.open_ticket.set(21);
    let ui = note.tex_copy.with(|ui| *ui);
    ui.start_dialog(21, captured2);
    ui.phase.set(TexCopyPhase::WorkerRunning);
    let state_worker = note.tex_save_control_state() == TexSaveControlState::Pending;
    note.clear_save_result();
    let clear_worker_preserves = note.tex_copy.with(|ui| {
        ui.phase.get_untracked() == TexCopyPhase::WorkerRunning
            && ui.ticket.get_untracked() == Some(21)
            && ui.context.with(|slot| {
                slot.as_ref()
                    .is_some_and(|context| context.ticket == 21 && !context.invalidated)
            })
    });
    let ui = note.tex_copy.with(|ui| *ui);
    ui.clear_result();
    let state_idle = note.tex_save_control_state() == TexSaveControlState::Available;

    let summary = format!(
        "{state_dialog}|{state_result}|{result_not_pending}|{state_worker}|{clear_worker_preserves}|{state_idle}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-copy-state-probe")
        .title("TeX copy state probe")
        .content(move || text(summary.clone()).test_id("tex-copy-state-probe"))
}

#[test]
fn copy_state_pending_worker_clear_and_restoration_are_exact() -> Result<(), String> {
    let summary = read_probe(Root::of::<CopyStateProbe>(), "id:tex-copy-state-probe")?;
    assert_eq!(summary, "true|true|true|true|true|true|0");
    Ok(())
}

#[component]
fn InitialBlockProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    note.sync();
    let before = note.open_ticket.get_untracked();

    note.save_phase.set(SavePhase::DialogPending);
    let save_dialog_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let save_dialog_no_start =
        note.open_ticket.get_untracked() == before && note.tex_copy_phase() == TexCopyPhase::Idle;
    note.save_phase.set(SavePhase::WorkerRunning);
    let save_worker_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let save_worker_no_start =
        note.open_ticket.get_untracked() == before && note.tex_copy_phase() == TexCopyPhase::Idle;
    note.save_phase.set(SavePhase::Idle);

    note.trash_reservations.set(vec![TrashReservation {
        open,
        revision: Revision::default(),
        generation: 0,
        discard: false,
        display_name: "x".to_owned(),
    }]);
    let trash_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let trash_no_start =
        note.open_ticket.get_untracked() == before && note.tex_copy_phase() == TexCopyPhase::Idle;
    note.trash_reservations.set(Vec::new());

    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("lease");
    let lease_blocked = !note.tex_copy_available_untracked();
    note.begin_tex_copy();
    let lease_no_start =
        note.open_ticket.get_untracked() == before && note.tex_copy_phase() == TexCopyPhase::Idle;
    drop(lease);

    let summary = format!(
        "{save_dialog_blocked}|{save_dialog_no_start}|{save_worker_blocked}|{save_worker_no_start}|{trash_blocked}|{trash_no_start}|{lease_blocked}|{lease_no_start}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-copy-initial-block-probe")
        .title("TeX copy initial block probe")
        .content(move || text(summary.clone()).test_id("tex-copy-initial-block-probe"))
}

#[test]
fn initial_blocks_reject_copy_before_dialog_or_port() -> Result<(), String> {
    let summary = read_probe(
        Root::of::<InitialBlockProbe>(),
        "id:tex-copy-initial-block-probe",
    )?;
    assert_eq!(summary, "true|true|true|true|true|true|true|true|0");
    Ok(())
}

#[component]
fn MissingCatalogErrorProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let snapshot = missing_catalog_snapshot();
    note.locale_snapshot.set(snapshot.clone());
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    note.sync();
    let before_title = note
        .session
        .with(|session| session.view().tabs[0].title.clone());
    let before_editor = note.view.get_untracked().active_tex.expect("active").text;
    note.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexSaveExists));
    let error_id = note.tex_copy_error_id() == Some(MessageId::TexSaveExists);
    let error_text = note.tex_copy_error_text().unwrap_or_default();
    let status_none = note.tex_copy_status_id().is_none();
    let still_available = note.tex_copy_available();
    let after_title = note
        .session
        .with(|session| session.view().tabs[0].title.clone());
    let after_editor = note.view.get_untracked().active_tex.expect("active").text;
    let source_unchanged = before_title == after_title && before_editor == after_editor;
    let summary = format!(
        "{error_id}|{error_text}|{status_none}|{still_available}|{source_unchanged}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-copy-missing-error-probe")
        .title("TeX copy missing error probe")
        .content(move || {
            view()
                .flex_col()
                .child(crate::note::tex_copy_view::copy_feedback(note))
                .child(text(summary.clone()).test_id("tex-copy-missing-error-state"))
        })
}

#[test]
fn missing_catalog_target_exists_renders_unavailable_error_without_state_change()
-> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<MissingCatalogErrorProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-save-copy-error")?;
    let error = app
        .screen()
        .accessibility(Some("id:tex-save-copy-error"))?
        .expect("error node")
        .name;
    assert_eq!(error, "[unavailable]");
    assert!(!app.screen().matches("id:tex-save-copy-status")?);
    let state = app
        .screen()
        .accessibility(Some("id:tex-copy-missing-error-state"))?
        .expect("state")
        .name;
    assert_eq!(state, "true|[unavailable]|true|true|true|0");
    Ok(())
}
