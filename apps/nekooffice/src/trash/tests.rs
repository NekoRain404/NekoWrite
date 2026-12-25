#![allow(clippy::field_reassign_with_default)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use nekooffice_docs::{ActiveView, OpenId, Revision};
use nekooffice_localization::MessageId;
use nekooffice_platform::trash::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashCaptured, TrashDeleteOutcome, TrashEntryInfo,
    TrashListOutcome, TrashPort, TrashRecoverOutcome, TrashRefusal, TrashRestoreOutcome,
    TrashRetireOutcome, TrashRootEpoch, TrashState,
};
use nekooffice_platform::{CancelFlag, SelectedFileTarget};
use nsh_core::prelude::*;

use super::copy::{TrashMessage, format_unix_time};
use super::service::{MoveStage, MoveWorkerResult, RECONCILE_MAX_ATTEMPTS, reconcile_guarded};
use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteUi, TrashReservation};
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::root_session::TrashGuard;
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};

fn make_note() -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(selected(), existing(), read()),
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

fn reservation(open: OpenId, revision: Revision, generation: u64) -> TrashReservation {
    TrashReservation {
        open,
        revision,
        generation,
        discard: false,
        display_name: "note.md".to_owned(),
    }
}

#[component]
fn StaleResultProbe() -> impl IntoElement {
    let note = make_note();
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    note.sync();
    let revision = note
        .view
        .get_untracked()
        .active_doc
        .expect("active doc")
        .revision;
    note.trash_reservations
        .set(vec![reservation(open, revision, 2)]);
    note.trash_notice.set(None);
    note.trash_error.set(None);
    note.trash_move_status.set(None);

    note.apply_move_result(1, MoveWorkerResult::Moved);
    let stale_moved =
        note.trash_reservation_active() && note.trash_notice.get_untracked().is_none();
    note.apply_move_result(
        1,
        MoveWorkerResult::Failed(TrashMessage::plain(
            MessageId::TrashMoveFailedNothingChanged,
        )),
    );
    let stale_failed =
        note.trash_error.get_untracked().is_none() && note.trash_reservation_active();
    note.handle_move_stage(
        1,
        MoveStage::Reconcile {
            entry_id: "old".to_owned(),
            name: "note.md".to_owned(),
        },
    );
    let stale_reconcile =
        note.trash_move_status.get_untracked().is_none() && note.trash_reservation_active();

    note.apply_move_result(
        2,
        MoveWorkerResult::Failed(TrashMessage::with(MessageId::TrashDeleteFailed, "note.md")),
    );
    let matching_failed =
        !note.trash_reservation_active() && note.trash_error.get_untracked().is_some();
    note.apply_move_result(2, MoveWorkerResult::Moved);
    let late_after_clear = !note.trash_reservation_active()
        && note.trash_error.get_untracked().is_some()
        && note.view.get_untracked().tabs.len() == 1;
    let summary = format!(
        "{stale_moved}|{stale_failed}|{stale_reconcile}|{matching_failed}|{late_after_clear}"
    );
    nsh_core::element::desktop::window()
        .id("trash-stale-probe")
        .content(move || text(summary.clone()).test_id("trash-stale-probe"))
}

#[test]
fn stale_old_move_results_never_clear_new_reservation_or_emit_final_state() -> Result<(), String> {
    use nsh_core::element::Root;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;

    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<StaleResultProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:trash-stale-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:trash-stale-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true");
    Ok(())
}

#[test]
fn frozen_trash_copy_renders_from_structured_messages_in_english() {
    let snapshot = crate::snapshot::LocaleSnapshot::bootstrap();
    let render = |message: TrashMessage| message.render(&snapshot);
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashOpen)),
        "Recycle Bin…"
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashMoveConfirmTitle, "n.md")),
        "Move “n.md” to Recycle Bin?"
    );
    assert_eq!(
        render(TrashMessage::with(
            MessageId::TrashMoveConfirmDescription,
            "this data folder"
        )),
        "It will leave this data folder and stay recoverable until you delete it permanently."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashDirtyTitle, "n.md")),
        "Save changes before moving “n.md” to Recycle Bin?"
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashSaveFailed)),
        "Couldn’t save. The document was not moved."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashCheckingTitle, "n.md")),
        "Checking whether “n.md” was moved…"
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashRestoreOccupied, "n.md")),
        "Can’t restore “n.md” because its original location is occupied. Nothing was overwritten."
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashRestoreUnavailable)),
        "Open the vault that contains this document to restore it."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashDeleteTitle, "n.md")),
        "Delete “n.md” permanently?"
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashDeleteDescription)),
        "This cannot be undone."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashDeleteFailed, "n.md")),
        "Couldn’t delete “n.md”. It is still in Recycle Bin."
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashEmptyTitle)),
        "Recycle Bin is empty"
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashEmptyDescription)),
        "Deleted documents stay here until you delete them permanently."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashRestoreSuccess, "n.md")),
        "Restored “n.md” to its original location."
    );
    assert_eq!(
        render(TrashMessage::with(MessageId::TrashDeleteSuccess, "n.md")),
        "Deleted “n.md” permanently."
    );
    assert_eq!(
        render(TrashMessage::plain(MessageId::TrashMoveRootChanged)),
        "The authorized data folder changed; nothing was moved."
    );
}

struct FakeState {
    recover: VecDeque<TrashRecoverOutcome>,
    list: VecDeque<TrashListOutcome>,
    refuse_recover: bool,
    recover_calls: usize,
    list_calls: usize,
}

#[derive(Clone)]
struct FakePort {
    state: Arc<Mutex<FakeState>>,
}

impl TrashPort for FakePort {
    fn contains_target(&self, _: &SelectedFileTarget) -> bool {
        false
    }
    fn capture(&self, _: TrashCaptureRequest, _: &CancelFlag) -> TrashCaptureOutcome {
        TrashCaptureOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn retire(&self, _: TrashCaptured, _: &CancelFlag) -> TrashRetireOutcome {
        TrashRetireOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn restore(&self, _: &str, _: TrashRootEpoch, _: &CancelFlag) -> TrashRestoreOutcome {
        TrashRestoreOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn delete_permanently(&self, _: &str, _: TrashRootEpoch, _: &CancelFlag) -> TrashDeleteOutcome {
        TrashDeleteOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn list(&self, _: TrashRootEpoch) -> TrashListOutcome {
        let mut state = self.state.lock().unwrap();
        state.list_calls += 1;
        state
            .list
            .pop_front()
            .unwrap_or_else(|| TrashListOutcome::Listed(Vec::new()))
    }
    fn recover(&self, _: TrashRootEpoch) -> TrashRecoverOutcome {
        let mut state = self.state.lock().unwrap();
        state.recover_calls += 1;
        state.recover.pop_front().unwrap_or({
            if state.refuse_recover {
                TrashRecoverOutcome::Refused(TrashRefusal::Unavailable)
            } else {
                TrashRecoverOutcome::Recovered
            }
        })
    }
}

struct FakeGuard {
    port: FakePort,
}

impl TrashGuard for FakeGuard {
    fn port(&self) -> &dyn TrashPort {
        &self.port
    }
    fn root_epoch(&self) -> TrashRootEpoch {
        TrashRootEpoch::new(1).unwrap()
    }
}

fn fake_guard(
    recover: Vec<TrashRecoverOutcome>,
    list: Vec<TrashListOutcome>,
    refuse_recover: bool,
) -> (FakeGuard, Arc<Mutex<FakeState>>) {
    let state = Arc::new(Mutex::new(FakeState {
        recover: recover.into(),
        list: list.into(),
        refuse_recover,
        recover_calls: 0,
        list_calls: 0,
    }));
    (
        FakeGuard {
            port: FakePort {
                state: Arc::clone(&state),
            },
        },
        state,
    )
}

fn trash_entry(id: &str, name: &str, state: TrashState, attention: Option<&str>) -> TrashEntryInfo {
    TrashEntryInfo {
        id: id.to_owned(),
        display_name: name.to_owned(),
        original_parent: String::new(),
        deleted_at_unix_secs: 1,
        size: 1,
        state,
        attention: attention.map(str::to_owned),
        quarantine_name: None,
        can_restore: state == TrashState::Retired,
        can_delete: state == TrashState::Retired,
    }
}

#[test]
fn reconcile_maps_needs_attention_immediately_with_reason_and_releases() {
    let (guard, state) = fake_guard(
        vec![TrashRecoverOutcome::Recovered],
        vec![TrashListOutcome::Listed(vec![trash_entry(
            "new-id",
            "note.md",
            TrashState::NeedsAttention,
            Some("quarantine mismatch"),
        )])],
        false,
    );
    let result = reconcile_guarded(&guard, "new-id".to_owned());
    assert_eq!(
        result,
        MoveWorkerResult::Failed(TrashMessage::with(
            MessageId::TrashNeedsAttentionReason,
            "quarantine mismatch"
        ))
    );
    let state = state.lock().unwrap();
    assert_eq!(state.list_calls, 1);
    assert_eq!(state.recover_calls, 1);
}

#[test]
fn reconcile_permanent_refused_is_bounded_then_needs_attention() {
    let (guard, state) = fake_guard(Vec::new(), Vec::new(), true);
    let started = std::time::Instant::now();
    let result = reconcile_guarded(&guard, "new-id".to_owned());
    assert_eq!(
        result,
        MoveWorkerResult::Failed(TrashMessage::plain(MessageId::TrashMoveNeedsAttention))
    );
    let state = state.lock().unwrap();
    assert_eq!(state.recover_calls, RECONCILE_MAX_ATTEMPTS);
    assert_eq!(state.list_calls, 0);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn reconcile_never_matches_an_older_same_name_retired_entry() {
    let (guard, state) = fake_guard(
        vec![TrashRecoverOutcome::Recovered],
        vec![TrashListOutcome::Listed(vec![trash_entry(
            "old-id",
            "note.md",
            TrashState::Retired,
            None,
        )])],
        false,
    );
    let result = reconcile_guarded(&guard, "new-id".to_owned());
    assert_eq!(
        result,
        MoveWorkerResult::Failed(TrashMessage::plain(
            MessageId::TrashMoveFailedNothingChanged
        ))
    );
    assert_eq!(state.lock().unwrap().list_calls, 1);
}

#[test]
fn reconcile_retries_recoverable_states_then_moves_on_exact_identity() {
    let (guard, state) = fake_guard(
        vec![
            TrashRecoverOutcome::Recovered,
            TrashRecoverOutcome::Recovered,
        ],
        vec![
            TrashListOutcome::Listed(vec![trash_entry(
                "new-id",
                "note.md",
                TrashState::RetireIntent,
                None,
            )]),
            TrashListOutcome::Listed(vec![trash_entry(
                "new-id",
                "note.md",
                TrashState::Retired,
                None,
            )]),
        ],
        false,
    );
    assert_eq!(
        reconcile_guarded(&guard, "new-id".to_owned()),
        MoveWorkerResult::Moved
    );
    let state = state.lock().unwrap();
    assert_eq!(state.list_calls, 2);
    assert_eq!(state.recover_calls, 2);
}

#[component]
fn AllowTrashGateProbe() -> impl IntoElement {
    use crate::note::{NoteKind, SaveCopyPhase, SavePhase};

    fn fresh(dirty: bool) -> NoteUi {
        let note = make_note();
        let open = note
            .session
            .with(|session| session.new_note(NoteKind::Md))
            .expect("note");
        if dirty {
            let generation = note
                .session
                .with(|session| session.mount_editor(open))
                .expect("mount");
            note.session
                .with(|session| session.edit_from_editor(open, generation, None, "body"))
                .expect("edit");
        }
        note.sync();
        note
    }

    let mut bits = Vec::new();
    let note = fresh(false);
    note.save_phase.set(SavePhase::DialogPending);
    note.save_ticket.set(Some(7));
    note.begin_save_allow_trash();
    bits.push(
        note.save_phase.get_untracked() == SavePhase::DialogPending
            && note.save_ticket.get_untracked() == Some(7)
            && !note.file_lease_busy_untracked(),
    );

    let note = fresh(false);
    note.open_pending.set(true);
    note.begin_save_allow_trash();
    bits.push(
        note.open_pending.get_untracked() && note.save_phase.get_untracked() == SavePhase::Idle,
    );

    let note = fresh(false);
    note.save_copy_phase.set(SaveCopyPhase::DialogPending);
    note.begin_save_allow_trash();
    bits.push(
        note.save_copy_phase.get_untracked() == SaveCopyPhase::DialogPending
            && note.save_phase.get_untracked() == SavePhase::Idle,
    );

    let note = fresh(false);
    note.history_restore_pending.set(true);
    note.begin_save_allow_trash();
    bits.push(
        note.history_restore_pending.get_untracked()
            && note.save_phase.get_untracked() == SavePhase::Idle,
    );

    let note = fresh(false);
    note.file_lease
        .get()
        .store(true, std::sync::atomic::Ordering::SeqCst);
    note.begin_save_allow_trash();
    let lease_blocked = note.save_phase.get_untracked() == SavePhase::Idle;
    note.file_lease
        .get()
        .store(false, std::sync::atomic::Ordering::SeqCst);
    bits.push(lease_blocked);

    let note = fresh(true);
    let open = note.session.with(|session| match session.active() {
        ActiveView::Document(open) => open,
        _ => panic!("active doc"),
    });
    let _ = note.session.with(|session| session.begin_close_tab(open));
    note.sync();
    note.begin_save_allow_trash();
    bits.push(note.prompt_live_untracked() && note.save_phase.get_untracked() == SavePhase::Idle);

    // Bound target stale-state rechecks in save_and_move_now.
    let note = make_note();
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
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
    let target_id = nekooffice_docs::SaveTargetId::new("first-save:trash-probe");
    let ticket = match note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    {
        crate::note::FirstSaveStart::Started { ticket, .. } => ticket,
        _ => panic!("first save ticket"),
    };
    let _ = note
        .session
        .with(|session| session.complete_first_save(ticket, nekooffice_docs::SaveOutcome::Saved));
    let file_target = SelectedFileTarget::new("/tmp/nko/trash-save-probe.md").expect("target");
    assert!(note.session.with(|session| {
        session.record_bound_target(open, target_id, file_target.clone(), None)
    }));
    note.sync();
    let clean_snapshot = note.view.get_untracked().active_doc.expect("doc");
    let stale_clean = crate::note::TrashTarget {
        open,
        target: file_target.clone(),
        display_name: "trash-save-probe.md".to_owned(),
        dirty: true,
        revision: clean_snapshot.revision,
    };
    note.save_and_move_now(&stale_clean);
    bits.push(
        !note.trash_reservation_active()
            && note.trash_after_save.get_untracked().is_none()
            && note
                .trash_error
                .get_untracked()
                .is_some_and(|message| message.id == MessageId::TrashChangedBeforeMove),
    );

    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("remount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "changed"))
        .expect("edit again");
    note.sync();
    let dirty_snapshot = note.view.get_untracked().active_doc.expect("doc");
    assert!(dirty_snapshot.dirty);
    let dirty_target = crate::note::TrashTarget {
        open,
        target: file_target,
        display_name: "trash-save-probe.md".to_owned(),
        dirty: true,
        revision: dirty_snapshot.revision,
    };
    note.save_and_move_now(&dirty_target);
    bits.push(
        !note.trash_reservation_active()
            && note.trash_after_save.get_untracked().is_none()
            && !note.file_lease_busy_untracked()
            && note.status.get_untracked()
                == Some(crate::selector::static_text(
                    &crate::snapshot::LocaleSnapshot::bootstrap(),
                    MessageId::NoteSaveNoBaseline,
                )),
    );

    let summary: String = bits
        .into_iter()
        .map(|ok| if ok { '1' } else { '0' })
        .collect();
    nsh_core::element::desktop::window()
        .id("allow-trash-gate-probe")
        .content(move || text(summary.clone()).test_id("allow-trash-gate-state"))
}

#[test]
fn allow_trash_save_still_checks_every_other_save_gate() -> Result<(), String> {
    use nsh_core::element::Root;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;

    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<AllowTrashGateProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:allow-trash-gate-state")?;
    let node = app
        .screen()
        .accessibility(Some("id:allow-trash-gate-state"))?
        .expect("probe node");
    assert_eq!(node.name, "11111111");
    Ok(())
}

#[test]
fn unix_time_formatting_is_readable_utc() {
    assert_eq!(format_unix_time(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(format_unix_time(1_700_000_000), "2023-11-14 22:13:20 UTC");
    assert_eq!(format_unix_time(951_782_400), "2000-02-29 00:00:00 UTC");
}
