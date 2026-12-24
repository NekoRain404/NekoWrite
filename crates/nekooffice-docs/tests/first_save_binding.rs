//! First-save tickets for targetless documents (NKO-101/102/103).
//!
//! A first save mints a ticket while the tab still has no bound target. Only a
//! matching Saved or Unknown result binds the target; Failed/Cancelled leave the
//! tab unbound so the user can choose another path, while Unknown locks the tab
//! under that target and can never report success.

use nekooffice_docs::{
    CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt, OpenId, OpenResult,
    Refusal, Revision, SaveOutcome, SaveResult, SaveTargetId, SaveTicket, TabSnapshot, Workspace,
    WriterFormat,
};

fn open_note(w: &mut Workspace, id: &str) -> OpenId {
    match w.open_document(id, id, WriterFormat::Md) {
        OpenResult::Opened(open) => open,
        other => panic!("expected opened tab, got {other:?}"),
    }
}

fn open_bound(w: &mut Workspace, id: &str) -> OpenId {
    let open = open_note(w, id);
    w.bind_save_target(open, format!("bound-{id}"))
        .expect("test save target binds");
    open
}

fn edit(w: &mut Workspace, open: OpenId) -> Revision {
    w.edit(open).expect("edit accepted")
}

fn snapshot(w: &Workspace, open: OpenId) -> TabSnapshot {
    w.snapshot(open).expect("tab should exist")
}

fn prompt(progress: CloseProgress) -> ClosePrompt {
    match progress {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    }
}

fn answer(w: &mut Workspace, prompt: &ClosePrompt, decision: CloseDecision) -> CloseProgress {
    match w.answer_close(prompt.token, decision) {
        CloseAnswer::Progress(progress) => progress,
        CloseAnswer::StaleAnswer => panic!("answer unexpectedly stale"),
    }
}

fn closed(progress: CloseProgress) -> Vec<OpenId> {
    match progress {
        CloseProgress::Done(closed) => closed,
        other => panic!("expected done, got {other:?}"),
    }
}

#[test]
fn targetless_clean_revision_zero_starts_ticket_without_binding() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "a");
    let before = snapshot(&w, a);
    assert_eq!(before.target, None);
    assert_eq!((before.revision.get(), before.saved_revision.get()), (0, 0));
    assert!(!before.dirty && !before.saving && !before.reconciling);

    let ticket = w
        .begin_save_to_new_target(a, "target-first")
        .expect("clean revision zero can start a first-save ticket");
    assert_eq!(ticket.open, a);
    assert_eq!(ticket.revision.get(), 0);
    assert_eq!(ticket.owner.get(), 1);
    assert_eq!(ticket.target, SaveTargetId::new("target-first"));
    assert!(ticket.number > 0);

    let in_flight = snapshot(&w, a);
    assert_eq!(
        in_flight.target, None,
        "target stays unbound while in flight"
    );
    assert!(in_flight.saving);
    assert!(!in_flight.dirty);
    assert!(!in_flight.reconciling);
    assert_eq!(in_flight.revision, before.revision);
    assert_eq!(in_flight.saved_revision, before.saved_revision);
}

#[test]
fn already_bound_target_refuses_first_save_without_mutation() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    let before = snapshot(&w, a);
    assert_eq!(
        w.begin_save_to_new_target(a, "other-target"),
        Err(Refusal::SaveTargetMismatch(a))
    );
    assert_eq!(snapshot(&w, a), before);
    assert!(!snapshot(&w, a).saving);
}

#[test]
fn reconcile_input_and_in_flight_refuse_first_save_without_mutation() {
    let mut locked = Workspace::new();
    let a = open_bound(&mut locked, "a");
    edit(&mut locked, a);
    let ticket = locked.begin_save(a).expect("bound ticket");
    assert_eq!(
        locked.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let before = snapshot(&locked, a);
    assert_eq!(
        locked.begin_save_to_new_target(a, "next"),
        Err(Refusal::Reconciling(a))
    );
    assert_eq!(snapshot(&locked, a), before);

    let mut input = Workspace::new();
    let b = open_note(&mut input, "b");
    let token = input.begin_input(b).expect("composition");
    let before = snapshot(&input, b);
    assert_eq!(
        input.begin_save_to_new_target(b, "next"),
        Err(Refusal::InputPending(b))
    );
    assert_eq!(snapshot(&input, b), before);
    assert_eq!(before.target, None);
    assert!(!before.saving);
    assert!(input.cancel_input(b, token));

    let mut busy = Workspace::new();
    let c = open_note(&mut busy, "c");
    let first = busy.begin_save_to_new_target(c, "one").expect("first");
    let before = snapshot(&busy, c);
    assert_eq!(
        busy.begin_save_to_new_target(c, "two"),
        Err(Refusal::AlreadySaving(first))
    );
    assert_eq!(snapshot(&busy, c), before);
    assert_eq!(snapshot(&busy, c).target, None);
}

#[test]
fn saved_first_ticket_binds_and_only_clears_captured_revision() {
    let mut w = Workspace::new();
    let clean = open_note(&mut w, "clean");
    let ticket = w
        .begin_save_to_new_target(clean, "clean-target")
        .expect("clean ticket");
    assert_eq!(snapshot(&w, clean).target, None);
    let completion = w.complete_save(ticket.clone(), SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::Clean);
    assert!(completion.close.is_none());
    let saved = snapshot(&w, clean);
    assert_eq!(saved.target, Some(SaveTargetId::new("clean-target")));
    assert_eq!((saved.revision.get(), saved.saved_revision.get()), (0, 0));
    assert!(!saved.dirty && !saved.saving && !saved.reconciling);
    assert_eq!(
        w.begin_save(clean),
        Err(Refusal::NotDirty(clean)),
        "saved targetless clean revision zero is now clean and bound"
    );
    assert_eq!(
        w.begin_save_to_new_target(clean, "second-target"),
        Err(Refusal::SaveTargetMismatch(clean))
    );

    let mut dirty = Workspace::new();
    let open = open_note(&mut dirty, "dirty");
    assert_eq!(edit(&mut dirty, open).get(), 1);
    let ticket = dirty
        .begin_save_to_new_target(open, "dirty-target")
        .expect("dirty ticket");
    assert!(ticket.revision.get() == 1);
    assert_eq!(edit(&mut dirty, open).get(), 2);
    let completion = dirty.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::StillDirty);
    let still = snapshot(&dirty, open);
    assert_eq!(still.target, Some(SaveTargetId::new("dirty-target")));
    assert_eq!((still.revision.get(), still.saved_revision.get()), (2, 1));
    assert!(still.dirty && !still.saving && !still.reconciling);
}

#[test]
fn unknown_first_ticket_binds_and_locks_even_for_clean_revision_zero() {
    let mut w = Workspace::new();
    let clean = open_note(&mut w, "clean");
    let ticket = w
        .begin_save_to_new_target(clean, "clean-target")
        .expect("clean ticket");
    let completion = w.complete_save(ticket.clone(), SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert!(completion.close.is_none());
    let locked = snapshot(&w, clean);
    assert_eq!(locked.target, Some(SaveTargetId::new("clean-target")));
    assert!(locked.reconciling && !locked.saving);
    assert!(!locked.dirty, "revision zero remains clean but locked");
    assert_eq!((locked.revision.get(), locked.saved_revision.get()), (0, 0));

    assert_eq!(
        w.begin_save_to_new_target(clean, "other"),
        Err(Refusal::Reconciling(clean))
    );
    assert_eq!(
        w.bind_save_target(clean, SaveTargetId::new("clean-target")),
        Err(Refusal::Reconciling(clean))
    );
    assert_eq!(
        w.advance_owner_generation(clean),
        Err(Refusal::Reconciling(clean))
    );
    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(w.cancel_save(ticket).result, SaveResult::Stale);
    assert_eq!(snapshot(&w, clean), locked, "stale receipts cannot unlock");
    assert_eq!(
        w.begin_close(clean),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(clean), vec![])
    );

    let mut dirty_w = Workspace::new();
    let dirty = open_note(&mut dirty_w, "dirty");
    edit(&mut dirty_w, dirty);
    let ticket = dirty_w
        .begin_save_to_new_target(dirty, "dirty-target")
        .expect("dirty ticket");
    assert_eq!(
        dirty_w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let locked_dirty = snapshot(&dirty_w, dirty);
    assert_eq!(locked_dirty.target, Some(SaveTargetId::new("dirty-target")));
    assert!(locked_dirty.reconciling && locked_dirty.dirty);
    assert_eq!(
        (
            locked_dirty.revision.get(),
            locked_dirty.saved_revision.get()
        ),
        (1, 0)
    );
    assert_eq!(
        dirty_w.begin_close(dirty),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(dirty), vec![])
    );
}

#[test]
fn first_unknown_lock_blocks_every_close_set_containing_it() {
    let mut w = Workspace::new();
    let anchor = open_bound(&mut w, "anchor");
    let locked = open_note(&mut w, "locked");
    let dirty = open_note(&mut w, "dirty");
    edit(&mut w, dirty);
    let ticket = w
        .begin_save_to_new_target(locked, "locked-target")
        .expect("first ticket");
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert_eq!(
        w.begin_close(locked),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
    );
    assert_eq!(
        w.begin_close_others(anchor),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
    );
    assert_eq!(
        w.begin_close_right(anchor),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
    );
    assert_eq!(
        w.begin_close_window(),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
    );
    assert_eq!(w.tabs().len(), 3, "whole-set blocks remove nothing");
    assert_eq!(closed(w.begin_close(anchor)), vec![anchor]);
    assert!(w.snapshot(locked).is_some());
    assert!(snapshot(&w, locked).reconciling);
    assert!(snapshot(&w, dirty).dirty);
}

#[test]
fn failed_and_cancelled_first_saves_stay_unbound_and_allow_retry_with_another_target() {
    let mut failed = Workspace::new();
    let a = open_note(&mut failed, "a");
    assert_eq!(edit(&mut failed, a).get(), 1);
    let first = failed
        .begin_save_to_new_target(a, "first-target")
        .expect("first ticket");
    let completion = failed.complete_save(first.clone(), SaveOutcome::Failed);
    assert_eq!(completion.result, SaveResult::Failed);
    assert!(completion.close.is_none());
    let after = snapshot(&failed, a);
    assert_eq!(after.target, None);
    assert!(after.dirty && !after.saving && !after.reconciling);
    assert_eq!((after.revision.get(), after.saved_revision.get()), (1, 0));
    assert_eq!(
        failed
            .complete_save(first.clone(), SaveOutcome::Saved)
            .result,
        SaveResult::Stale
    );
    assert_eq!(failed.cancel_save(first).result, SaveResult::Stale);
    assert_eq!(
        snapshot(&failed, a),
        after,
        "late ticket cannot bind or mutate"
    );

    let retry = failed
        .begin_save_to_new_target(a, "second-target")
        .expect("retry with another target");
    assert!(retry.number > 0);
    assert_eq!(snapshot(&failed, a).target, None);
    assert_eq!(
        failed.complete_save(retry, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let saved = snapshot(&failed, a);
    assert_eq!(saved.target, Some(SaveTargetId::new("second-target")));
    assert_eq!((saved.revision.get(), saved.saved_revision.get()), (1, 1));
    assert!(!saved.dirty && !saved.reconciling);

    let mut cancelled = Workspace::new();
    let b = open_note(&mut cancelled, "b");
    assert_eq!(edit(&mut cancelled, b).get(), 1);
    let first = cancelled
        .begin_save_to_new_target(b, "cancel-target")
        .expect("cancel ticket");
    let completion = cancelled.cancel_save(first.clone());
    assert_eq!(completion.result, SaveResult::Cancelled);
    assert!(completion.close.is_none());
    let after = snapshot(&cancelled, b);
    assert_eq!(after.target, None);
    assert!(after.dirty && !after.saving && !after.reconciling);
    assert_eq!(
        cancelled.complete_save(first, SaveOutcome::Unknown).result,
        SaveResult::Stale
    );
    assert_eq!(snapshot(&cancelled, b), after);

    let retry = cancelled
        .begin_save_to_new_target(b, "cancel-retry")
        .expect("retry after cancellation");
    assert_eq!(
        cancelled.complete_save(retry, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        snapshot(&cancelled, b).target,
        Some(SaveTargetId::new("cancel-retry"))
    );

    let mut clean = Workspace::new();
    let c = open_note(&mut clean, "c");
    let ticket = clean
        .begin_save_to_new_target(c, "clean-fail")
        .expect("clean ticket");
    assert_eq!(
        clean.complete_save(ticket, SaveOutcome::Failed).result,
        SaveResult::Failed
    );
    let after = snapshot(&clean, c);
    assert_eq!(after.target, None);
    assert!(!after.dirty && !after.saving && !after.reconciling);
    let retry = clean
        .begin_save_to_new_target(c, "clean-retry")
        .expect("clean retry");
    assert_eq!(
        clean.complete_save(retry, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        snapshot(&clean, c).target,
        Some(SaveTargetId::new("clean-retry"))
    );
}

#[test]
fn stale_first_tickets_cannot_bind_or_lock() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "a");
    let initial_revision = snapshot(&w, a).revision;
    assert_eq!(edit(&mut w, a).get(), 1);
    let ticket = w
        .begin_save_to_new_target(a, "target-a")
        .expect("first ticket");
    let before = snapshot(&w, a);
    assert!(before.saving && before.target.is_none() && !before.reconciling);

    let other = open_note(&mut w, "other");
    let other_before = snapshot(&w, other);

    let mut owner_ws = Workspace::new();
    let owner_tab = open_bound(&mut owner_ws, "owner");
    assert_eq!(
        owner_ws
            .advance_owner_generation(owner_tab)
            .expect("advance")
            .get(),
        2
    );
    edit(&mut owner_ws, owner_tab);
    let owner_ticket = owner_ws.begin_save(owner_tab).expect("owner-two ticket");
    assert_eq!(owner_ticket.owner.get(), 2);

    let forged = [
        SaveTicket {
            target: SaveTargetId::new("target-wrong"),
            ..ticket.clone()
        },
        SaveTicket {
            open: other,
            ..ticket.clone()
        },
        SaveTicket {
            number: ticket.number + 1,
            ..ticket.clone()
        },
        SaveTicket {
            revision: initial_revision,
            ..ticket.clone()
        },
        SaveTicket {
            owner: owner_ticket.owner,
            ..ticket.clone()
        },
    ];
    for wrong in forged {
        for outcome in [SaveOutcome::Saved, SaveOutcome::Unknown] {
            let completion = w.complete_save(wrong.clone(), outcome);
            assert_eq!(completion.result, SaveResult::Stale);
            assert!(completion.close.is_none());
            assert_eq!(snapshot(&w, a), before, "wrong ticket mutates nothing");
            assert_eq!(snapshot(&w, other), other_before);
            assert!(!snapshot(&w, a).reconciling);
        }
    }

    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let locked = snapshot(&w, a);
    assert_eq!(locked.target, Some(SaveTargetId::new("target-a")));
    assert!(locked.reconciling);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(snapshot(&w, a), locked);
}

#[test]
fn bind_save_target_rejects_provisional_in_flight_but_keeps_bound_rules() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "a");
    let ticket = w
        .begin_save_to_new_target(a, "first-target")
        .expect("first ticket");
    let before = snapshot(&w, a);
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("first-target")),
        Err(Refusal::AlreadySaving(ticket.clone()))
    );
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("other-target")),
        Err(Refusal::AlreadySaving(ticket.clone()))
    );
    assert_eq!(snapshot(&w, a), before);
    assert_eq!(before.target, None);
    assert!(before.saving);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Failed).result,
        SaveResult::Failed
    );
    let after = snapshot(&w, a);
    assert_eq!(after.target, None);
    assert!(!after.saving);
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("after-failure")),
        Ok(())
    );
}

#[test]
fn bind_save_target_bound_inflight_idempotence_is_unchanged() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("bound ticket");
    let before = snapshot(&w, a);
    assert_eq!(w.bind_save_target(a, SaveTargetId::new("bound-a")), Ok(()));
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("different")),
        Err(Refusal::SaveTargetMismatch(a))
    );
    assert_eq!(snapshot(&w, a), before);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(snapshot(&w, a).target, Some(SaveTargetId::new("bound-a")));
}

#[test]
fn targetless_close_save_still_reports_no_save_target_and_keeps_prompt() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "a");
    edit(&mut w, a);
    let p = prompt(w.begin_close(a));
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Save),
        CloseProgress::Blocked(CloseBlock::NoSaveTarget(a), vec![])
    );
    let snap = snapshot(&w, a);
    assert_eq!(snap.target, None);
    assert!(snap.dirty && !snap.saving && !snap.reconciling);
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Discard),
        CloseProgress::Done(vec![a])
    );
    assert!(w.snapshot(a).is_none());
}

#[test]
fn closed_and_reopened_tabs_reject_old_first_save_tickets() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "same");
    let ticket = w
        .begin_save_to_new_target(a, "old-target")
        .expect("first ticket");
    assert_eq!(w.cancel_save(ticket.clone()).result, SaveResult::Cancelled);
    assert_eq!(closed(w.begin_close(a)), vec![a]);

    let reopened = open_note(&mut w, "same");
    assert_ne!(reopened, a);
    let fresh = snapshot(&w, reopened);
    assert_eq!(fresh.target, None);
    assert_eq!(fresh.owner.get(), 1);
    assert!(!fresh.dirty && !fresh.saving && !fresh.reconciling);

    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Stale
    );
    let after = snapshot(&w, reopened);
    assert_eq!(
        after, fresh,
        "old tickets cannot bind or lock a reopened tab"
    );
    assert_eq!(
        w.begin_save_to_new_target(reopened, "new-target")
            .expect("fresh first save")
            .target,
        SaveTargetId::new("new-target")
    );
}

#[test]
fn first_save_for_missing_open_returns_no_such_tab() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "gone");
    assert_eq!(closed(w.begin_close(a)), vec![a]);
    assert_eq!(
        w.begin_save_to_new_target(a, "missing-target"),
        Err(Refusal::NoSuchTab(a))
    );
    assert!(w.tabs().is_empty());
}

#[test]
fn first_save_rejection_priority_follows_frozen_check_order() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    edit(&mut w, a);
    let live = w.begin_save(a).expect("bound ticket");
    let token = w
        .begin_input(a)
        .expect("composition while save is in flight");
    let before = snapshot(&w, a);
    assert!(before.saving && before.input_pending && before.target.is_some());
    assert_eq!(
        w.begin_save_to_new_target(a, "new-target"),
        Err(Refusal::InputPending(a)),
        "input pending outranks in-flight and target mismatch"
    );
    assert_eq!(snapshot(&w, a), before);
    assert!(w.cancel_input(a, token));
    let after_input = snapshot(&w, a);
    assert_eq!(
        w.begin_save_to_new_target(a, "new-target"),
        Err(Refusal::AlreadySaving(live.clone())),
        "in-flight outranks target mismatch"
    );
    assert_eq!(snapshot(&w, a), after_input);

    let mut locked = Workspace::new();
    let b = open_bound(&mut locked, "b");
    edit(&mut locked, b);
    let ticket = locked.begin_save(b).expect("bound ticket");
    assert_eq!(
        locked.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let before_locked = snapshot(&locked, b);
    let token = locked
        .begin_input(b)
        .expect("composition after reconcile lock");
    assert_eq!(
        locked.begin_save_to_new_target(b, "new-target"),
        Err(Refusal::Reconciling(b)),
        "reconcile lock outranks input pending and target mismatch"
    );
    assert!(locked.cancel_input(b, token));
    assert_eq!(snapshot(&locked, b), before_locked);
}

#[test]
fn first_save_in_flight_blocks_single_and_window_close() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "a");
    let ticket = w
        .begin_save_to_new_target(a, "in-flight-target")
        .expect("first ticket");
    let before = snapshot(&w, a);
    assert_eq!(
        w.begin_close(a),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(a), vec![])
    );
    assert_eq!(snapshot(&w, a), before);
    assert_eq!(
        w.begin_close_window(),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(a), vec![])
    );
    assert_eq!(snapshot(&w, a), before);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
}

#[test]
fn duplicate_first_saved_ticket_is_stale_and_leaves_state_unchanged() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "duplicate");
    let ticket = w
        .begin_save_to_new_target(a, "duplicate-target")
        .expect("first ticket");
    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let saved = snapshot(&w, a);
    let duplicate = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(duplicate.result, SaveResult::Stale);
    assert!(duplicate.close.is_none());
    assert_eq!(snapshot(&w, a), saved);
}

#[test]
fn first_saved_clean_revision_zero_advances_owner_without_revision_change() {
    let mut w = Workspace::new();
    let a = open_note(&mut w, "owner");
    let ticket = w
        .begin_save_to_new_target(a, "owner-target")
        .expect("first ticket");
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let before = snapshot(&w, a);
    assert_eq!(before.owner.get(), 1);
    let advanced = w
        .advance_owner_generation(a)
        .expect("clean bound idle tab can advance");
    assert_eq!(advanced.get(), 2);
    let after = snapshot(&w, a);
    assert_eq!(after.owner, advanced);
    assert_eq!(after.target, Some(SaveTargetId::new("owner-target")));
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.saved_revision, before.saved_revision);
    assert_eq!((after.revision.get(), after.saved_revision.get()), (0, 0));
    assert!(!after.dirty && !after.saving && !after.reconciling);
    assert_eq!(w.begin_save(a), Err(Refusal::NotDirty(a)));
}
