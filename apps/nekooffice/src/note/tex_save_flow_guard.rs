//! Headless probes for TeX save guard order, invalidation and docs Stale.

use super::*;
use crate::note::note_file_lease::FileWorkerLease;
use crate::note::note_session_save::FirstSaveStart;
use crate::note::save_copy::SaveCopyPhase;
use crate::note::{CLOSE_SAVE_PENDING, NoteFilePorts, NoteKind, NoteSeed, TrashReservation};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_docs::{Revision, SaveTargetId};
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};
use nekooffice_platform::{
    SelectedFileCreation, SelectedFilePort, SelectedFileTarget, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::path::PathBuf;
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

fn seed_tex(
    note: &NoteUi,
    body: &str,
) -> (
    nekooffice_docs::OpenId,
    u64,
    super::super::note_session_tex_save::CapturedTexSave,
) {
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, body))
        .expect("edit");
    note.sync();
    let captured = note
        .session
        .with(|session| session.capture_active_tex_save())
        .expect("capture");
    (open, generation, captured)
}

fn dialog_state(
    note: &NoteUi,
    ticket: u64,
    captured: super::super::note_session_tex_save::CapturedTexSave,
) {
    note.open_ticket.set(ticket);
    note.save_ticket.set(Some(ticket));
    note.save_docs_ticket.with(|slot| *slot = None);
    note.save_phase.set(SavePhase::DialogPending);
    note.tex_save_context.with(|slot| {
        *slot = Some(TexSaveContext {
            ticket,
            display: 1,
            captured,
            target: None,
            invalidated: false,
        })
    });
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

#[component]
fn InvalidatedDialogProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let (_, _, captured) = seed_tex(&note, "body");
    dialog_state(&note, 7, captured);
    let blocked = note.save_close_blocked();
    let marked = note
        .tex_save_context
        .with(|slot| slot.as_ref().is_some_and(|context| context.invalidated));
    note.finish_tex_save_dialog(7, Ok(Some(PathBuf::from("/tmp/invalidated.tex"))));
    let cleared = note.tex_save_context.with(|slot| slot.is_none())
        && !note.open_pending.get_untracked()
        && note.close_blocked.get_untracked().is_none();
    let error = note.save_error.get_untracked().unwrap_or_default();
    let title = note
        .session
        .with(|session| session.view().tabs[0].title.clone());
    let summary = format!(
        "{blocked}|{marked}|{cleared}|{error}|{}|{}",
        calls.load(Ordering::SeqCst),
        title
    );
    nsh_core::element::desktop::window()
        .id("tex-save-invalidated-probe")
        .title("TeX save invalidated probe")
        .content(move || text(summary.clone()).test_id("tex-save-invalidated-probe"))
}

#[component]
fn StaleAndOldTicketProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let (open, _, captured) = seed_tex(&note, "body");
    let target = SelectedFileTarget::new_tex("/tmp/stale.tex").expect("target");
    let target_id = SaveTargetId::new("tex-first-save:1");
    let FirstSaveStart::Started {
        ticket: docs_ticket,
        ..
    } = note
        .session
        .with(|session| session.begin_tex_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("docs ticket");
    };
    let _ = note
        .session
        .with(|session| session.complete_tex_first_save(docs_ticket.clone(), SaveOutcome::Failed));
    note.open_ticket.set(7);
    note.save_ticket.set(Some(7));
    note.save_docs_ticket.with(|slot| *slot = Some(docs_ticket));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.tex_save_context.with(|slot| {
        *slot = Some(TexSaveContext {
            ticket: 7,
            display: 1,
            captured,
            target: Some(target),
            invalidated: false,
        })
    });
    note.finish_tex_save_worker(
        7,
        Ok((
            7,
            SelectedFileCreation::not_created(SelectedFileWriteOutcome::Failed),
        )),
    );
    let stale_error = note.save_error.get_untracked().unwrap_or_default();
    let stale_snapshot = note
        .session
        .with(|session| session.workspace.snapshot(open).expect("snap"));
    let stale_title = stale_snapshot.title.clone();
    let stale_bound = stale_snapshot.target.is_some();
    note.save_error.set(None);

    let (_, _, captured) = seed_tex(&note, "newer");
    dialog_state(&note, 9, captured);
    note.open_error.set(None);
    note.finish_tex_save_dialog(8, Ok(Some(PathBuf::from("/tmp/old.tex"))));
    let old_kept = note.save_phase.get_untracked() == SavePhase::DialogPending
        && note
            .tex_save_context
            .with(|slot| slot.as_ref().is_some_and(|context| context.ticket == 9))
        && note.open_error.get_untracked().is_none();
    let worker_captured = note
        .tex_save_context
        .with(|slot| slot.as_ref().map(|context| context.captured.clone()))
        .expect("captured");
    note.open_ticket.set(10);
    note.save_ticket.set(10.into());
    note.save_phase.set(SavePhase::WorkerRunning);
    note.tex_save_context.with(|slot| {
        *slot = Some(TexSaveContext {
            ticket: 10,
            display: 2,
            captured: worker_captured,
            target: None,
            invalidated: false,
        })
    });
    note.finish_tex_save_worker(
        9,
        Ok((
            9,
            SelectedFileCreation::not_created(SelectedFileWriteOutcome::Failed),
        )),
    );
    let old_worker_ignored = note.save_phase.get_untracked() == SavePhase::WorkerRunning
        && note
            .tex_save_context
            .with(|slot| slot.as_ref().is_some_and(|context| context.ticket == 10))
        && note.save_error.get_untracked().is_none();
    let summary = format!(
        "{stale_error}|{stale_title}|{stale_bound}|{old_kept}|{old_worker_ignored}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-save-stale-probe")
        .title("TeX save stale probe")
        .content(move || text(summary.clone()).test_id("tex-save-stale-probe"))
}

#[component]
fn BlockerAndEditDialogProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls.clone())));
    let (open, generation, captured) = seed_tex(&note, "body");
    note.open_pending.set(true);
    let open_blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    note.open_pending.set(false);
    note.save_copy_phase.set(SaveCopyPhase::DialogPending);
    let copy_blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    note.save_copy_phase.set(SaveCopyPhase::Idle);
    note.trash_reservations.set(vec![TrashReservation {
        open,
        revision: Revision::default(),
        generation: 0,
        discard: false,
        display_name: "x".to_owned(),
    }]);
    let trash_blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    note.trash_reservations.set(Vec::new());
    note.history_restore_pending.set(true);
    let history_blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    note.history_restore_pending.set(false);
    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("lease");
    let lease_blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    drop(lease);
    let available = note.tex_save_control_state() == TexSaveControlState::Available;

    dialog_state(&note, 11, captured);
    let _ = note
        .session
        .with(|session| session.tex_edit(open, generation, None, "changed"));
    note.finish_tex_save_dialog(11, Ok(Some(PathBuf::from("/tmp/edit.tex"))));
    let edit_error = note.save_error.get_untracked().unwrap_or_default();
    let edit_targetless = note.session.with(|session| {
        session
            .workspace
            .snapshot(open)
            .expect("snap")
            .target
            .is_none()
    });
    let summary = format!(
        "{open_blocked}|{copy_blocked}|{trash_blocked}|{history_blocked}|{lease_blocked}|{available}|{edit_error}|{edit_targetless}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-save-blocker-probe")
        .title("TeX save blocker probe")
        .content(move || text(summary.clone()).test_id("tex-save-blocker-probe"))
}

#[component]
fn DisplayProbe() -> impl IntoElement {
    let calls = Arc::new(AtomicUsize::new(0));
    let note = note(Arc::new(CountingPort(calls)));
    let _ = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let _ = note.session.with(|session| session.mount_editor(open));
    note.sync();
    note.begin_tex_save();
    let display = note
        .tex_save_context
        .with(|slot| slot.as_ref().map(|context| context.display).unwrap_or(999));
    let pending = note.save_phase.get_untracked() == SavePhase::DialogPending;
    let summary = format!("{display}|{pending}");
    nsh_core::element::desktop::window()
        .id("tex-save-display-probe")
        .title("TeX save display probe")
        .content(move || text(summary.clone()).test_id("tex-save-display-probe"))
}

fn missing_catalog_snapshot() -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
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
    LocaleSnapshot::from_resolved(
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
    let (open, _, captured) = seed_tex(&note, "body");
    let available = note.tex_save_available();
    let reason_none = note.tex_save_reason_text().is_none();
    let error_none = note.tex_save_error_text().is_none();
    let status_none = note.tex_save_status_text().is_none();
    let action = text_for(&snapshot, Message::new(MessageId::TexSave));
    let pending_copy = text_for(&snapshot, Message::new(MessageId::TexSavePending));
    let unknown_copy = text_for(&snapshot, Message::new(MessageId::TexSaveUnknown));

    note.save_phase.set(SavePhase::DialogPending);
    let pending_state = note.tex_save_control_state() == TexSaveControlState::Pending;
    let pending_reason_none = note.tex_save_reason_text().is_none();
    let pending_error_none = note.tex_save_error_text().is_none();
    let close_triggered = note.save_close_blocked();
    let close_copy_ok = note.close_blocked.get_untracked().as_deref() == Some(CLOSE_SAVE_PENDING);
    note.close_blocked.set(None);
    note.save_phase.set(SavePhase::Idle);

    let target_id = SaveTargetId::new("tex-first-save:missing");
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_tex_first_save(open, captured.revision, target_id))
    else {
        panic!("ticket");
    };
    let _ = note
        .session
        .with(|session| session.complete_tex_first_save(ticket, SaveOutcome::Unknown));
    note.sync();
    let reconciling = note.tex_save_control_state() == TexSaveControlState::Reconciling;
    let unknown_error = note.tex_save_error_text().unwrap_or_default();
    let unknown_reason_none = note.tex_save_reason_text().is_none();
    let unknown_status_none = note.tex_save_status_text().is_none();
    let summary = format!(
        "{available}|{reason_none}|{error_none}|{status_none}|{action}|{pending_copy}|{unknown_copy}|{pending_state}|{pending_reason_none}|{pending_error_none}|{close_triggered}|{close_copy_ok}|{reconciling}|{unknown_error}|{unknown_reason_none}|{unknown_status_none}|{}",
        calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("tex-save-missing-probe")
        .title("TeX save missing catalog probe")
        .content(move || text(summary.clone()).test_id("tex-save-missing-probe"))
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
fn invalidated_current_dialog_clears_and_never_reaches_path_or_port() -> Result<(), String> {
    let name = read_probe(
        Root::of::<InvalidatedDialogProbe>(),
        "id:tex-save-invalidated-probe",
    )?;
    assert_eq!(
        name,
        "true|true|true|The save could not be started; no file was written.|0|Untitled LaTeX"
    );
    Ok(())
}

#[test]
fn docs_stale_and_old_ticket_are_distinct() -> Result<(), String> {
    let name = read_probe(
        Root::of::<StaleAndOldTicketProbe>(),
        "id:tex-save-stale-probe",
    )?;
    assert_eq!(
        name,
        "The save result could not be applied because the tab changed; the file may or may not have been created. Check it before retrying.|Untitled LaTeX|false|true|true|0"
    );
    Ok(())
}

#[test]
fn blockers_and_edit_during_dialog_fail_closed() -> Result<(), String> {
    let name = read_probe(
        Root::of::<BlockerAndEditDialogProbe>(),
        "id:tex-save-blocker-probe",
    )?;
    assert_eq!(
        name,
        "true|true|true|true|true|true|The save could not be started; no file was written.|true|0"
    );
    Ok(())
}

#[cfg(test)]
mod session_tests {
    use super::*;
    use crate::note::note_session_save::FirstSaveStart;
    use crate::note::{NoteSeed, NoteSession, TabTitleKind};
    use nekooffice_docs::{SaveOutcome, SaveResult, SaveTargetId};
    use nekooffice_platform::{
        CancelFlag, CreatedFileBaseline, LinuxSelectedFilePort, SelectedFilePort,
        SelectedFileWriteRequest,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    fn target(raw: &str) -> SelectedFileTarget {
        SelectedFileTarget::new_tex(raw).expect("target")
    }

    fn baseline() -> CreatedFileBaseline {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "nko-tex-save-baseline-{}-{}.tex",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let target =
            SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("temp target");
        let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1).expect("request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let baseline = creation.created_baseline().cloned().expect("baseline");
        let _ = std::fs::remove_file(path);
        baseline
    }

    #[test]
    fn saved_clean_and_still_dirty_bind_title_and_unknown_binds_without_title() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        session
            .tex_edit(open, generation, None, "body")
            .expect("edit");
        let captured = session.capture_active_tex_save().expect("capture");
        let target_id = SaveTargetId::new("tex-first-save:1");
        let FirstSaveStart::Started { ticket, .. } =
            session.begin_tex_first_save(open, captured.revision, target_id.clone())
        else {
            panic!("ticket");
        };
        let completion = session.complete_tex_first_save(ticket, SaveOutcome::Saved);
        assert_eq!(completion.result, SaveResult::Clean);
        assert!(session.record_tex_bound_target(
            open,
            target_id,
            target("/tmp/out.tex"),
            Some(baseline())
        ));
        assert_eq!(
            session.workspace.snapshot(open).expect("snap").title,
            "out.tex"
        );
        assert_eq!(session.tex_tabs[&open].title_kind, TabTitleKind::Literal);
        assert!(session.capture_active_tex_save().is_err());

        let mut unknown = NoteSession::new(NoteSeed::default());
        let open = unknown.new_tex().expect("tex");
        let captured = unknown.capture_active_tex_save().expect("capture");
        let target_id = SaveTargetId::new("tex-first-save:2");
        let FirstSaveStart::Started { ticket, .. } =
            unknown.begin_tex_first_save(open, captured.revision, target_id.clone())
        else {
            panic!("ticket");
        };
        assert_eq!(
            unknown
                .complete_tex_first_save(ticket, SaveOutcome::Unknown)
                .result,
            SaveResult::Unknown
        );
        assert!(unknown.record_tex_bound_target(open, target_id, target("/tmp/u.tex"), None));
        let snapshot = unknown.workspace.snapshot(open).expect("snap");
        assert!(snapshot.reconciling);
        assert_eq!(snapshot.title, "Untitled LaTeX");
        assert_eq!(
            unknown.tex_tabs[&open].title_kind,
            TabTitleKind::TexUntitled
        );
    }
}

#[test]
fn save_context_uses_tex_tabs_display_number() -> Result<(), String> {
    let name = read_probe(Root::of::<DisplayProbe>(), "id:tex-save-display-probe")?;
    assert_eq!(name, "2|true");
    Ok(())
}

#[test]
fn missing_catalog_keeps_save_action_and_state_behavior() -> Result<(), String> {
    let name = read_probe(
        Root::of::<MissingCatalogProbe>(),
        "id:tex-save-missing-probe",
    )?;
    assert_eq!(
        name,
        "true|true|true|true|[unavailable]|[unavailable]|[unavailable]|true|true|true|true|true|true|[unavailable]|true|true|0"
    );
    Ok(())
}
