use super::*;
use nekooffice_localization::MessageId;

fn checking_bound_setup() -> (NoteUi, OpenId, BoundSaveContext, u64) {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let capture = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    let BoundSaveBegin::Started(ticket) = note
        .session
        .with(|session| session.begin_bound_save(&capture))
    else {
        panic!("expected bound ticket");
    };
    let attempt = ticket.number;
    let context = BoundSaveContext {
        open,
        target_id: capture.target_id.clone(),
        target: capture.target.clone(),
        baseline: capture.baseline.clone(),
        docs_ticket: ticket,
        attempt,
    };
    note.save_ticket.set(Some(attempt));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.bound_save_context
        .with(|slot| *slot = Some(context.clone()));
    (note, open, context, attempt)
}

#[component]
pub(super) fn BoundStaleTargetProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.session.with(|session| {
        session
            .tabs
            .get_mut(&open)
            .expect("tab")
            .bound_target
            .as_mut()
            .expect("bound")
            .target_id = SaveTargetId::new("stale-target");
    });
    let new_baseline = real_baseline_named("should-not-apply");
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Replaced {
                baseline: new_baseline.clone(),
            }),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let view = note.view.get_untracked().active_doc.expect("active");
    let summary = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        note.save_error.get_untracked() == Some(MessageId::NoteReplaceReplacedStale),
        note.save_status.get_untracked().is_none(),
        note.save_phase.get_untracked() == SavePhase::Result,
        !snap.reconciling
            && !snap.saving
            && snap.dirty
            && snap.target == Some(context.target_id.clone()),
        bound.as_ref().is_some_and(|b| {
            b.target == context.target
                && b.baseline.as_ref() == Some(&context.baseline)
                && b.baseline.as_ref() != Some(&new_baseline)
        }),
        view.target_bound && !view.reconciling,
        note.save_ticket.get_untracked().is_none()
            && note.bound_save_context.with(|slot| slot.is_none()),
        !note.file_lease.with(|lease| lease.load(Ordering::SeqCst))
    );
    nsh_core::element::desktop::window()
        .id("stale-target-probe")
        .title("Stale target probe")
        .content(move || text(summary.clone()).test_id("stale-target-probe"))
}

#[component]
pub(super) fn BoundStaleBaselineProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.session.with(|session| {
        session
            .tabs
            .get_mut(&open)
            .expect("tab")
            .bound_target
            .as_mut()
            .expect("bound")
            .baseline = None;
    });
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let view = note.view.get_untracked().active_doc.expect("active");
    let summary = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        note.save_error.get_untracked() == Some(MessageId::NoteReplaceStaleResult),
        note.save_status.get_untracked().is_none(),
        !snap.reconciling
            && !snap.saving
            && snap.dirty
            && snap.target == Some(context.target_id.clone()),
        bound
            .as_ref()
            .is_some_and(|b| b.target == context.target && b.baseline.is_none()),
        view.target_bound && !view.reconciling && !view.baseline_available,
        note.save_ticket.get_untracked().is_none()
            && note.bound_save_context.with(|slot| slot.is_none()),
        !note.file_lease.with(|lease| lease.load(Ordering::SeqCst)),
        note.save_phase.get_untracked() == SavePhase::Result
    );
    nsh_core::element::desktop::window()
        .id("stale-baseline-probe")
        .title("Stale baseline probe")
        .content(move || text(summary.clone()).test_id("stale-baseline-probe"))
}

#[component]
pub(super) fn BoundStaleTicketProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let ignored = note.save_phase.get_untracked() == SavePhase::WorkerRunning
        && note.save_ticket.get_untracked() == Some(attempt)
        && note.save_error.get_untracked().is_none()
        && note
            .session
            .with(|session| session.workspace.snapshot(open))
            .is_some_and(|snap| {
                snap.saving && !snap.reconciling && snap.target == Some(context.target_id.clone())
            })
        && note.bound_save_context.with(|slot| slot.is_some());
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let settled = note.save_error.get_untracked() == Some(MessageId::NoteReplaceChanged)
        && note.save_phase.get_untracked() == SavePhase::Result
        && note
            .session
            .with(|session| session.workspace.snapshot(open))
            .is_some_and(|snap| {
                !snap.saving
                    && !snap.reconciling
                    && snap.dirty
                    && snap.target == Some(context.target_id.clone())
            });
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let old_ignored_after_result = note.save_error.get_untracked()
        == Some(MessageId::NoteReplaceChanged)
        && note.save_phase.get_untracked() == SavePhase::Result
        && note
            .session
            .with(|session| {
                session
                    .tabs
                    .get(&open)
                    .and_then(|tab| tab.bound_target.clone())
            })
            .is_some_and(|bound| bound.target == context.target && bound.baseline.is_some());
    let summary = format!("{ignored}|{settled}|{old_ignored_after_result}");
    nsh_core::element::desktop::window()
        .id("stale-ticket-probe")
        .title("Stale ticket probe")
        .content(move || text(summary.clone()).test_id("stale-ticket-probe"))
}

#[component]
pub(super) fn BoundUnknownLateProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Unknown),
        )),
    );
    let unknown_settled = note.save_error.get_untracked() == Some(MessageId::NoteReplaceUnknown)
        && note.save_phase.get_untracked() == SavePhase::Result;
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let late_ignored = note.save_error.get_untracked() == Some(MessageId::NoteReplaceUnknown)
        && note.save_status.get_untracked().is_none()
        && note.save_phase.get_untracked() == SavePhase::Result
        && snap.reconciling
        && !snap.saving
        && snap.target == Some(context.target_id.clone())
        && bound.as_ref().is_some_and(|b| {
            b.target == context.target && b.baseline.as_ref() == Some(&context.baseline)
        })
        && note.save_ticket.get_untracked().is_none()
        && note.bound_save_context.with(|slot| slot.is_none())
        && !note.file_lease.with(|lease| lease.load(Ordering::SeqCst));
    let summary = format!("{unknown_settled}|{late_ignored}");
    nsh_core::element::desktop::window()
        .id("unknown-late-probe")
        .title("Unknown late probe")
        .content(move || text(summary.clone()).test_id("unknown-late-probe"))
}

#[component]
pub(super) fn OwnerMismatchProbe() -> impl IntoElement {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let captured = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    let snapshot = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let captured_matches = captured.owner == snapshot.owner
        && captured.revision == snapshot.revision
        && captured.bytes == b"changed"
        && captured.target.as_os_str() == std::ffi::OsStr::new("/tmp/nko/probe.md")
        && captured.baseline == real_baseline();
    let debug = format!("{captured:?}");
    let debug_redacted = !debug.contains("changed") && debug.contains("bytes_len: 7");

    let mut other = NoteSession::new(NoteSeed::default());
    let other_open = other.new_note(NoteKind::Md).expect("other note");
    let other_capture = other.capture_active_save().expect("other capture");
    let other_owner = match other.begin_first_save(
        other_open,
        other_capture.revision,
        SaveTargetId::new("owner:other"),
    ) {
        FirstSaveStart::Started {
            ticket: other_ticket,
            ..
        } => {
            let _ = other.complete_first_save(other_ticket, SaveOutcome::Saved);
            other
                .workspace
                .advance_owner_generation(other_open)
                .expect("advance owner")
        }
        _ => panic!("expected other first-save ticket"),
    };
    let mut wrong = captured.clone();
    wrong.owner = other_owner;
    let wrong_rejected = other_owner != captured.owner
        && note
            .session
            .with(|session| session.begin_bound_save(&wrong))
            == BoundSaveBegin::Blocked;
    let snap_after = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let wrong_zero_ticket = !snap_after.saving && snap_after.owner == captured.owner;
    let started_match = match note
        .session
        .with(|session| session.begin_bound_save(&captured))
    {
        BoundSaveBegin::Started(ticket) => {
            let matched = ticket.number > 0
                && ticket.owner == captured.owner
                && ticket.revision == captured.revision
                && ticket.target == captured.target_id;
            let _ = note
                .session
                .with(|session| session.complete_bound_save(ticket, SaveOutcome::Failed));
            matched
        }
        _ => false,
    };
    let summary = format!(
        "{captured_matches}|{debug_redacted}|{wrong_rejected}|{wrong_zero_ticket}|{started_match}"
    );
    nsh_core::element::desktop::window()
        .id("owner-mismatch-probe")
        .title("Owner mismatch probe")
        .content(move || text(summary.clone()).test_id("owner-mismatch-probe"))
}

#[component]
pub(super) fn OversizedBoundProbe() -> impl IntoElement {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let mut oversized = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    oversized.bytes = vec![b'a'; 8_388_609];
    let begin_too_large = note
        .session
        .with(|session| session.begin_bound_save(&oversized))
        == BoundSaveBegin::TooLarge;
    let no_ticket = !note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot")
        .saving;
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    let huge = "a".repeat(8_388_609);
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, &huge))
        .expect("edit huge");
    let capture_too_large = note.session.with(|session| session.capture_bound_save())
        == Err(BoundSaveCaptureError::TooLarge);
    let capture_no_ticket = !note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot")
        .saving;
    let summary = format!("{begin_too_large}|{no_ticket}|{capture_too_large}|{capture_no_ticket}");
    nsh_core::element::desktop::window()
        .id("oversized-bound-probe")
        .title("Oversized bound probe")
        .content(move || text(summary.clone()).test_id("oversized-bound-probe"))
}
