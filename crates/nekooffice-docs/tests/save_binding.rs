//! Save target, owner generation and fail-closed Unknown lock tests (NKO-102).
//!
//! Every flow uses the public `Workspace` boundary. Target ids are opaque
//! caller-supplied values; no path or filesystem operation is involved.

use nekooffice_docs::{
    ActiveView, CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt, OpenId,
    OpenResult, Refusal, Revision, SaveOutcome, SaveResult, SaveTargetId, SaveTicket, TabSnapshot,
    Workspace, WriterFormat,
};

fn open_doc(w: &mut Workspace, id: &str) -> OpenId {
    match w.open_document(id, id, WriterFormat::Doc) {
        OpenResult::Opened(open) => open,
        other => panic!("expected opened tab, got {other:?}"),
    }
}

fn bind(w: &mut Workspace, open: OpenId, target: &str) {
    w.bind_save_target(open, SaveTargetId::new(target))
        .expect("target binds");
}

fn open_bound(w: &mut Workspace, id: &str) -> OpenId {
    let open = open_doc(w, id);
    bind(w, open, &format!("target-{id}"));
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

fn lock_bound(w: &mut Workspace, id: &str) -> OpenId {
    let open = open_bound(w, id);
    edit(w, open);
    let ticket = w.begin_save(open).expect("save ticket");
    let completion = w.complete_save(ticket, SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert!(completion.close.is_none());
    let snap = snapshot(w, open);
    assert!(snap.reconciling && snap.dirty && !snap.saving);
    open
}

#[test]
fn bind_target_is_idempotent_and_refuses_rebind_or_missing_tab() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let fresh = snapshot(&w, a);
    assert_eq!(fresh.target, None);
    assert_eq!(fresh.owner.get(), 1);
    assert!(!fresh.reconciling);
    assert!(!fresh.dirty);

    assert_eq!(edit(&mut w, a).get(), 1);
    let before = snapshot(&w, a);
    assert_eq!(w.begin_save(a), Err(Refusal::NoSaveTarget(a)));
    assert_eq!(
        snapshot(&w, a),
        before,
        "targetless begin_save changes nothing"
    );

    bind(&mut w, a, "target-1");
    let bound = snapshot(&w, a);
    assert_eq!(bound.target, Some(SaveTargetId::new("target-1")));
    assert!(bound.dirty, "binding never clears dirty");
    assert_eq!(bound.revision.get(), 1);
    assert_eq!(bound.saved_revision.get(), 0);

    assert_eq!(w.bind_save_target(a, SaveTargetId::new("target-1")), Ok(()));
    assert_eq!(snapshot(&w, a), bound, "same-value bind is idempotent");
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("target-2")),
        Err(Refusal::SaveTargetMismatch(a))
    );
    assert_eq!(
        snapshot(&w, a),
        bound,
        "different target rebind is refused without mutation"
    );

    let gone = open_doc(&mut w, "gone");
    assert_eq!(closed(w.begin_close(gone)), vec![gone]);
    assert_eq!(
        w.bind_save_target(gone, SaveTargetId::new("target-gone")),
        Err(Refusal::NoSuchTab(gone))
    );
}

#[test]
fn save_ticket_binds_target_owner_revision_and_only_clears_captured_revision() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    assert!(!snapshot(&w, a).dirty);
    assert_eq!(w.begin_save(a), Err(Refusal::NotDirty(a)));
    assert_eq!(edit(&mut w, a).get(), 1);
    assert_eq!(edit(&mut w, a).get(), 2);
    let first = w.begin_save(a).expect("first ticket");
    assert_eq!(first.open, a);
    assert_eq!(first.revision.get(), 2);
    assert_eq!(first.owner.get(), 1);
    assert_eq!(first.target, SaveTargetId::new("target-a"));
    let saving = snapshot(&w, a);
    assert!(saving.saving && saving.dirty && !saving.reconciling);
    assert_eq!(w.begin_save(a), Err(Refusal::AlreadySaving(first.clone())));
    assert!(snapshot(&w, a).saving);

    assert_eq!(edit(&mut w, a).get(), 3);
    let dirty = snapshot(&w, a);
    assert_eq!((dirty.revision.get(), dirty.saved_revision.get()), (3, 0));
    let completion = w.complete_save(first.clone(), SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::StillDirty);
    assert!(completion.close.is_none());
    let after = snapshot(&w, a);
    assert_eq!(
        after.saved_revision.get(),
        2,
        "only captured revision cleared"
    );
    assert_eq!(after.revision.get(), 3);
    assert!(after.dirty && !after.saving);

    let duplicate = w.complete_save(first.clone(), SaveOutcome::Saved);
    assert_eq!(duplicate.result, SaveResult::Stale);
    assert!(duplicate.close.is_none());
    assert_eq!(snapshot(&w, a), after);
    assert_eq!(w.cancel_save(first.clone()).result, SaveResult::Stale);
    assert_eq!(snapshot(&w, a), after);

    let second = w.begin_save(a).expect("serial second ticket");
    assert!(second.number > first.number);
    assert_eq!(second.revision.get(), 3);
    assert_eq!(second.target, first.target);
    assert_eq!(second.owner, first.owner);
    assert_eq!(
        w.complete_save(second, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let clean = snapshot(&w, a);
    assert!(!clean.dirty && !clean.saving && !clean.reconciling);
    assert_eq!(clean.revision.get(), 3);
    assert_eq!(clean.saved_revision.get(), 3);
    assert_eq!(w.begin_save(a), Err(Refusal::NotDirty(a)));
}

#[test]
fn wrong_target_owner_revision_open_or_number_ticket_is_stale() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    let initial_revision = snapshot(&w, a).revision;
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("active ticket");
    let before = snapshot(&w, a);
    let forged = [
        SaveTicket {
            target: SaveTargetId::new("target-other"),
            ..ticket.clone()
        },
        SaveTicket {
            open: b,
            ..ticket.clone()
        },
        SaveTicket {
            revision: initial_revision,
            ..ticket.clone()
        },
        SaveTicket {
            number: ticket.number + 1,
            ..ticket.clone()
        },
    ];
    for wrong in forged {
        for outcome in [SaveOutcome::Saved, SaveOutcome::Unknown] {
            let completion = w.complete_save(wrong.clone(), outcome);
            assert_eq!(completion.result, SaveResult::Stale);
            assert!(completion.close.is_none());
            assert_eq!(snapshot(&w, a), before, "wrong ticket cannot reach tab a");
            assert!(!snapshot(&w, a).reconciling);
            assert_eq!(snapshot(&w, b).revision.get(), 0);
        }
    }
    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert!(snapshot(&w, a).reconciling);

    let mut owner_w = Workspace::new();
    let c = open_bound(&mut owner_w, "c");
    edit(&mut owner_w, c);
    let old = owner_w.begin_save(c).expect("owner-1 ticket");
    assert_eq!(
        owner_w
            .complete_save(old.clone(), SaveOutcome::Saved)
            .result,
        SaveResult::Clean
    );
    let owner2 = owner_w.advance_owner_generation(c).expect("owner advances");
    assert_eq!(owner2.get(), 2);
    edit(&mut owner_w, c);
    let current = owner_w.begin_save(c).expect("owner-2 ticket");
    assert_eq!(current.owner.get(), 2);
    let before = snapshot(&owner_w, c);
    let stale_owner = SaveTicket {
        owner: old.owner,
        ..current.clone()
    };
    assert_eq!(
        owner_w
            .complete_save(stale_owner, SaveOutcome::Saved)
            .result,
        SaveResult::Stale
    );
    assert_eq!(
        owner_w.complete_save(old, SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(
        snapshot(&owner_w, c),
        before,
        "stale owner leaves state intact"
    );
    assert!(before.saving && before.dirty);
    assert_eq!(
        owner_w.complete_save(current, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!snapshot(&owner_w, c).dirty);
}

#[test]
fn wrong_owner_or_target_unknown_is_stale_without_locking_or_mutation() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    edit(&mut w, a);
    let old = w.begin_save(a).expect("owner-1 ticket");
    assert_eq!(
        w.complete_save(old.clone(), SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        w.advance_owner_generation(a).expect("owner advances").get(),
        2
    );
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("owner-2 ticket");
    let before = snapshot(&w, a);
    assert!(before.saving && before.dirty && !before.reconciling);
    let wrong_owner = SaveTicket {
        owner: old.owner,
        ..ticket.clone()
    };
    let wrong_target = SaveTicket {
        target: SaveTargetId::new("target-other"),
        ..ticket.clone()
    };
    for (label, wrong) in [("owner", wrong_owner), ("target", wrong_target)] {
        let completion = w.complete_save(wrong, SaveOutcome::Unknown);
        assert_eq!(
            completion.result,
            SaveResult::Stale,
            "wrong {label} Unknown must be stale"
        );
        assert!(completion.close.is_none());
        let after = snapshot(&w, a);
        assert_eq!(after, before, "wrong {label} Unknown changes nothing");
        assert_eq!(after.open, before.open);
        assert_eq!(after.doc_id, before.doc_id);
        assert_eq!(after.title, before.title);
        assert_eq!(after.format, before.format);
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.saved_revision, before.saved_revision);
        assert_eq!(after.target, before.target);
        assert_eq!(after.owner, before.owner);
        assert_eq!(after.dirty, before.dirty);
        assert_eq!(after.input_pending, before.input_pending);
        assert_eq!(after.saving, before.saving);
        assert!(!after.reconciling, "wrong {label} Unknown must not lock");
    }
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert!(snapshot(&w, a).reconciling);
}

#[test]
fn failed_and_cancelled_attempts_keep_dirty_and_allow_serial_retry() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    edit(&mut w, a);
    let failed = w.begin_save(a).expect("ticket to fail");
    let completion = w.complete_save(failed.clone(), SaveOutcome::Failed);
    assert_eq!(completion.result, SaveResult::Failed);
    assert!(completion.close.is_none());
    let after_fail = snapshot(&w, a);
    assert_eq!(
        (after_fail.revision.get(), after_fail.saved_revision.get()),
        (1, 0)
    );
    assert!(after_fail.dirty && !after_fail.saving && !after_fail.reconciling);
    assert_eq!(
        w.complete_save(failed, SaveOutcome::Failed).result,
        SaveResult::Stale
    );
    assert_eq!(snapshot(&w, a), after_fail);

    let cancelled = w.begin_save(a).expect("retry ticket to cancel");
    assert!(cancelled.number > 0);
    let completion = w.cancel_save(cancelled.clone());
    assert_eq!(completion.result, SaveResult::Cancelled);
    assert!(completion.close.is_none());
    let after_cancel = snapshot(&w, a);
    assert_eq!(after_cancel, after_fail, "cancel keeps dirty and revision");
    assert_eq!(
        w.complete_save(cancelled, SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(snapshot(&w, a), after_cancel);

    let retried = w.begin_save(a).expect("fresh retry ticket");
    assert_eq!(
        w.complete_save(retried, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let clean = snapshot(&w, a);
    assert!(!clean.dirty && !clean.saving && !clean.reconciling);
    assert_eq!(clean.saved_revision.get(), 1);
}

#[test]
fn unknown_enters_fail_closed_reconcile_lock_without_success_or_unlock() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    let b = open_bound(&mut w, "b");
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("ticket");
    let completion = w.complete_save(ticket.clone(), SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert!(completion.close.is_none());
    let locked = snapshot(&w, a);
    assert_eq!((locked.revision.get(), locked.saved_revision.get()), (1, 0));
    assert!(locked.reconciling && locked.dirty && !locked.saving);

    assert_eq!(w.begin_save(a), Err(Refusal::Reconciling(a)));
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("target-a")),
        Err(Refusal::Reconciling(a))
    );
    assert_eq!(
        w.bind_save_target(a, SaveTargetId::new("target-other")),
        Err(Refusal::Reconciling(a))
    );
    assert_eq!(w.advance_owner_generation(a), Err(Refusal::Reconciling(a)));
    assert_eq!(
        snapshot(&w, a),
        locked,
        "bind/owner failures mutate nothing"
    );

    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(
        w.complete_save(ticket.clone(), SaveOutcome::Unknown).result,
        SaveResult::Stale
    );
    assert_eq!(w.cancel_save(ticket).result, SaveResult::Stale);
    assert_eq!(snapshot(&w, a), locked, "stale receipts cannot unlock");

    match w.open_document("a", "a", WriterFormat::Doc) {
        OpenResult::Activated(open) => assert_eq!(open, a),
        other => panic!("expected activated, got {other:?}"),
    }
    assert_eq!(
        snapshot(&w, a),
        locked,
        "reopen/activate same document keeps lock"
    );

    edit(&mut w, b);
    let b_ticket = w.begin_save(b).expect("unrelated tab saves");
    assert_eq!(
        w.complete_save(b_ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let locked_after_b = snapshot(&w, a);
    assert!(locked_after_b.reconciling && locked_after_b.dirty);
    assert_eq!(locked_after_b.saved_revision.get(), 0);
    assert!(!snapshot(&w, b).dirty);
    assert_eq!(w.active(), ActiveView::Document(a));
}

#[test]
fn closed_and_reopened_tabs_reject_old_saved_and_unknown_tickets() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "doc");
    edit(&mut w, a);
    let old_ticket = w.begin_save(a).expect("ticket before close");
    assert_eq!(
        w.cancel_save(old_ticket.clone()).result,
        SaveResult::Cancelled
    );
    let p = prompt(w.begin_close(a));
    assert_eq!(closed(answer(&mut w, &p, CloseDecision::Discard)), vec![a]);
    assert_eq!(
        w.complete_save(old_ticket.clone(), SaveOutcome::Saved)
            .result,
        SaveResult::Stale
    );
    assert_eq!(
        w.complete_save(old_ticket.clone(), SaveOutcome::Unknown)
            .result,
        SaveResult::Stale
    );

    let reopened = open_doc(&mut w, "doc");
    assert_ne!(reopened, a);
    let fresh = snapshot(&w, reopened);
    assert_eq!(fresh.target, None);
    assert_eq!(fresh.owner.get(), 1);
    assert!(!fresh.reconciling && !fresh.dirty && !fresh.saving);
    assert_eq!((fresh.revision.get(), fresh.saved_revision.get()), (0, 0));
    assert_eq!(edit(&mut w, reopened).get(), 1);
    assert_eq!(
        w.complete_save(old_ticket.clone(), SaveOutcome::Saved)
            .result,
        SaveResult::Stale
    );
    assert_eq!(
        w.complete_save(old_ticket, SaveOutcome::Unknown).result,
        SaveResult::Stale
    );
    let after = snapshot(&w, reopened);
    assert_eq!((after.revision.get(), after.saved_revision.get()), (1, 0));
    assert!(after.dirty && !after.reconciling && !after.saving);
    assert_eq!(w.begin_save(reopened), Err(Refusal::NoSaveTarget(reopened)));
    bind(&mut w, reopened, "target-reopened");
    let ticket = w.begin_save(reopened).expect("fresh reopened target saves");
    assert_eq!(ticket.target, SaveTargetId::new("target-reopened"));
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
}

#[test]
fn locked_tab_blocks_every_close_set_containing_it() {
    let mut w = Workspace::new();
    let locked = lock_bound(&mut w, "locked");
    let clean = open_doc(&mut w, "clean");
    assert_eq!(
        w.begin_close(locked),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
    );
    assert!(w.snapshot(locked).is_some());
    assert_eq!(closed(w.begin_close(clean)), vec![clean]);
    assert!(w.snapshot(locked).is_some());
    assert!(snapshot(&w, locked).reconciling && snapshot(&w, locked).dirty);

    let mut others = Workspace::new();
    let anchor = open_doc(&mut others, "anchor");
    let locked_other = lock_bound(&mut others, "locked");
    let tail = open_doc(&mut others, "tail");
    assert_eq!(
        others.begin_close_others(anchor),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked_other), vec![])
    );
    assert_eq!(others.tabs().len(), 3);
    assert!(others.snapshot(anchor).is_some());
    assert!(others.snapshot(locked_other).is_some());
    assert!(others.snapshot(tail).is_some());
    assert_eq!(
        closed(others.begin_close_others(locked_other)),
        vec![anchor, tail]
    );
    assert!(others.snapshot(locked_other).is_some());

    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let clean = open_doc(&mut right, "clean");
    let locked_right = lock_bound(&mut right, "locked");
    let tail = open_doc(&mut right, "tail");
    assert_eq!(
        right.begin_close_right(anchor),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked_right), vec![])
    );
    assert_eq!(
        right.tabs().len(),
        4,
        "whole right set blocked before removal"
    );
    for open in [anchor, clean, locked_right, tail] {
        assert!(right.snapshot(open).is_some());
    }

    let mut window = Workspace::new();
    let clean = open_doc(&mut window, "clean");
    let locked_window = lock_bound(&mut window, "locked");
    assert_eq!(
        window.begin_close_window(),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked_window), vec![])
    );
    assert_eq!(window.tabs().len(), 2);
    assert!(window.snapshot(clean).is_some());
    assert!(window.snapshot(locked_window).is_some());
}

#[test]
fn late_prompt_and_final_review_reject_locked_targets() {
    for decision in [CloseDecision::Discard, CloseDecision::Save] {
        let mut w = Workspace::new();
        let locked = open_bound(&mut w, "x");
        edit(&mut w, locked);
        let p = prompt(w.begin_close(locked));
        let ticket = w.begin_save(locked).expect("independent ticket");
        assert!(
            w.complete_save(ticket, SaveOutcome::Unknown)
                .close
                .is_none()
        );
        assert_eq!(
            answer(&mut w, &p, decision),
            CloseProgress::Blocked(CloseBlock::ReconcileLocked(locked), vec![])
        );
        let snap = snapshot(&w, locked);
        assert!(snap.reconciling && snap.dirty && !snap.saving);
        assert_eq!(snap.saved_revision.get(), 0);
    }

    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    let b = open_bound(&mut w, "b");
    edit(&mut w, b);
    let p = prompt(w.begin_close_window());
    assert_eq!(p.target, b);
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("lock a during window round");
    assert!(
        w.complete_save(ticket, SaveOutcome::Unknown)
            .close
            .is_none()
    );
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(a), vec![])
    );
    assert_eq!(w.tabs().len(), 2);
    assert!(w.snapshot(a).is_some());
    assert!(w.snapshot(b).is_some());
    assert!(snapshot(&w, a).reconciling && snapshot(&w, b).dirty);
}

#[test]
fn close_save_receiving_unknown_keeps_tab_locked_and_dirty() {
    let mut w = Workspace::new();
    let a = open_bound(&mut w, "a");
    edit(&mut w, a);
    let p = prompt(w.begin_close(a));
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, a);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let completion = w.complete_save(ticket, SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert_eq!(
        completion.close,
        Some(CloseProgress::Blocked(
            CloseBlock::ReconcileLocked(a),
            vec![]
        ))
    );
    let snap = snapshot(&w, a);
    assert!(snap.reconciling && snap.dirty && !snap.saving);
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (1, 0));
    assert_eq!(
        w.begin_close(a),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(a), vec![])
    );

    let mut w2 = Workspace::new();
    let clean = open_doc(&mut w2, "clean");
    let b = open_bound(&mut w2, "b");
    edit(&mut w2, b);
    let p2 = prompt(w2.begin_close_window());
    let ticket = match answer(&mut w2, &p2, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, b);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let completion = w2.complete_save(ticket, SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert_eq!(
        completion.close,
        Some(CloseProgress::Blocked(
            CloseBlock::ReconcileLocked(b),
            vec![]
        ))
    );
    assert_eq!(w2.tabs().len(), 2);
    assert!(w2.snapshot(clean).is_some());
    assert!(w2.snapshot(b).is_some());
    assert!(snapshot(&w2, b).reconciling && snapshot(&w2, b).dirty);

    let mut w3 = Workspace::new();
    let anchor = open_doc(&mut w3, "anchor");
    let b3 = open_bound(&mut w3, "b3");
    let tail = open_doc(&mut w3, "tail");
    edit(&mut w3, b3);
    let p3 = prompt(w3.begin_close_others(anchor));
    assert_eq!(p3.target, b3);
    let ticket = match answer(&mut w3, &p3, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, b3);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let completion = w3.complete_save(ticket, SaveOutcome::Unknown);
    assert_eq!(completion.result, SaveResult::Unknown);
    assert_eq!(
        completion.close,
        Some(CloseProgress::Blocked(
            CloseBlock::ReconcileLocked(b3),
            vec![]
        ))
    );
    assert_eq!(w3.tabs().len(), 3);
    assert!(w3.snapshot(anchor).is_some());
    assert!(w3.snapshot(b3).is_some());
    assert!(w3.snapshot(tail).is_some());
    assert!(snapshot(&w3, b3).reconciling && snapshot(&w3, b3).dirty);
}

#[test]
fn targetless_close_save_reports_failure_and_keeps_prompt_dirty() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let p = prompt(w.begin_close(a));
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Save),
        CloseProgress::Blocked(CloseBlock::NoSaveTarget(a), vec![])
    );
    let snap = snapshot(&w, a);
    assert!(snap.dirty && !snap.saving && !snap.reconciling);
    assert_eq!(snap.target, None);
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (1, 0));
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        vec![a],
        "prompt stays live and Discard follows normal close semantics"
    );
    assert!(w.snapshot(a).is_none());

    let mut w2 = Workspace::new();
    let b = open_doc(&mut w2, "b");
    edit(&mut w2, b);
    let p = prompt(w2.begin_close(b));
    assert_eq!(
        answer(&mut w2, &p, CloseDecision::Save),
        CloseProgress::Blocked(CloseBlock::NoSaveTarget(b), vec![])
    );
    assert_eq!(
        answer(&mut w2, &p, CloseDecision::Cancel),
        CloseProgress::Cancelled(vec![])
    );
    let snap = snapshot(&w2, b);
    assert!(snap.dirty && !snap.saving && snap.target.is_none());
    let p2 = prompt(w2.begin_close(b));
    assert_ne!(p2.token, p.token);
    assert_eq!(
        closed(answer(&mut w2, &p2, CloseDecision::Discard)),
        vec![b]
    );
}

#[test]
fn owner_generation_advances_only_when_clean_bound_idle_and_keeps_revision() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    assert_eq!(snapshot(&w, a).owner.get(), 1);
    assert_eq!(w.advance_owner_generation(a), Err(Refusal::NoSaveTarget(a)));
    assert_eq!(snapshot(&w, a).owner.get(), 1);

    bind(&mut w, a, "target-a");
    let advanced = w.advance_owner_generation(a).expect("clean bound advances");
    assert_eq!(advanced.get(), 2);
    let snap = snapshot(&w, a);
    assert_eq!(snap.owner.get(), 2);
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (0, 0));
    assert!(!snap.dirty && !snap.reconciling && !snap.saving);

    edit(&mut w, a);
    let dirty = snapshot(&w, a);
    assert_eq!(w.advance_owner_generation(a), Err(Refusal::NotClean(a)));
    assert_eq!(snapshot(&w, a), dirty);

    let ticket = w.begin_save(a).expect("save dirty");
    assert_eq!(
        w.advance_owner_generation(a),
        Err(Refusal::AlreadySaving(ticket.clone()))
    );
    assert_eq!(snapshot(&w, a).owner.get(), 2);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );

    let input = w.begin_input(a).expect("composition");
    let before = snapshot(&w, a);
    assert_eq!(w.advance_owner_generation(a), Err(Refusal::InputPending(a)));
    assert_eq!(snapshot(&w, a), before);
    assert!(w.cancel_input(a, input));

    edit(&mut w, a);
    let locked_ticket = w.begin_save(a).expect("ticket to lock");
    assert_eq!(
        w.complete_save(locked_ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let locked = snapshot(&w, a);
    assert_eq!(w.advance_owner_generation(a), Err(Refusal::Reconciling(a)));
    assert_eq!(snapshot(&w, a), locked);
    assert_eq!(locked.owner.get(), 2);
    assert_eq!(locked.revision.get(), 2);
    assert_eq!(locked.saved_revision.get(), 1);

    let gone = open_doc(&mut w, "gone");
    assert_eq!(closed(w.begin_close(gone)), vec![gone]);
    assert_eq!(
        w.advance_owner_generation(gone),
        Err(Refusal::NoSuchTab(gone))
    );
}
