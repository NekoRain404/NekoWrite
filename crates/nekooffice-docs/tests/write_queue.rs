//! IME input safety, edit revisions and save-ticket tests (NKO-102).

use nekooffice_docs::{
    ActiveView, CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt, OpenId,
    OpenResult, Page, Refusal, Revision, SaveOutcome, SaveResult, TabSnapshot, Workspace,
    WriterFormat,
};

fn open_with(w: &mut Workspace, id: &str, title: &str, format: WriterFormat) -> OpenId {
    match w.open_document(id, title, format) {
        OpenResult::Opened(open) => {
            w.bind_save_target(open, format!("target-{id}"))
                .expect("test save target binds");
            open
        }
        other => panic!("expected opened tab, got {other:?}"),
    }
}

fn open_doc(w: &mut Workspace, id: &str) -> OpenId {
    open_with(w, id, id, WriterFormat::Doc)
}

fn edit(w: &mut Workspace, open: OpenId) -> Revision {
    match w.edit(open) {
        Ok(revision) => revision,
        Err(error) => panic!("edit refused: {error:?}"),
    }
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
fn ime_pending_is_orthogonal_and_blocks_switching_new_save_and_close() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    w.activate_document(a).expect("activate a");
    let token = w.begin_input(a).expect("composition starts");
    let snap = snapshot(&w, a);
    assert!(snap.input_pending);
    assert!(!snap.dirty);
    assert_eq!(snap.revision.get(), 0);
    assert_eq!(w.begin_input(a), Err(Refusal::AlreadyPending(a)));
    assert_eq!(w.activate_document(b), Err(Refusal::InputPending(a)));
    assert_eq!(w.show_page(Page::Home), Err(Refusal::InputPending(a)));
    assert_eq!(w.cycle(1), Err(Refusal::InputPending(a)));
    assert!(matches!(
        w.open_document("c", "c", WriterFormat::Doc),
        OpenResult::InputPending(active) if active == a
    ));
    assert!(matches!(
        w.new_document("d", "d", WriterFormat::Doc),
        OpenResult::InputPending(active) if active == a
    ));
    assert_eq!(w.begin_save(a), Err(Refusal::InputPending(a)));
    assert!(matches!(
        w.begin_close(a),
        CloseProgress::Blocked(CloseBlock::InputPending(target), closed)
            if target == a && closed.is_empty()
    ));
    assert!(matches!(
        w.begin_close_window(),
        CloseProgress::Blocked(CloseBlock::InputPending(target), _) if target == a
    ));
    assert_eq!(w.edit(a), Err(Refusal::InputPending(a)));
    assert_eq!(w.tabs().len(), 2);
    assert_eq!(w.active(), ActiveView::Document(a));

    assert_eq!(w.commit_input(a, token).map(Revision::get), Ok(1));
    assert_eq!(
        w.commit_input(a, token),
        Err(Refusal::StaleInput(a)),
        "a committed composition settles once"
    );
    let snap = snapshot(&w, a);
    assert!(!snap.input_pending);
    assert!(snap.dirty);
    assert_eq!(snap.revision.get(), 1);

    let cancelled = w.begin_input(a).expect("second composition");
    assert_eq!(w.begin_input(a), Err(Refusal::AlreadyPending(a)));
    assert!(w.cancel_input(a, cancelled));
    let snap = snapshot(&w, a);
    assert!(!snap.input_pending);
    assert!(snap.dirty);
    assert_eq!(snap.revision.get(), 1, "preedit is not body text");
    assert_eq!(w.commit_input(a, cancelled), Err(Refusal::StaleInput(a)));
    assert!(!w.cancel_input(a, cancelled));
}

#[test]
fn stale_input_tokens_never_reach_another_tab_or_a_reopened_one() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    w.activate_document(a).expect("activate a");
    let token_a = w.begin_input(a).expect("composition on a");
    assert!(w.cancel_input(a, token_a));
    w.activate_document(b).expect("switch after cancel");
    assert_eq!(w.commit_input(b, token_a), Err(Refusal::StaleInput(b)));
    assert_eq!(w.commit_input(a, token_a), Err(Refusal::StaleInput(a)));
    assert_eq!(snapshot(&w, a).revision.get(), 0);
    assert_eq!(snapshot(&w, b).revision.get(), 0);
    let token_b = w.begin_input(b).expect("composition on b");
    assert_eq!(
        w.commit_input(a, token_b),
        Err(Refusal::StaleInput(a)),
        "b's token cannot edit a"
    );
    assert_eq!(snapshot(&w, a).revision.get(), 0);
    assert_eq!(w.commit_input(b, token_b).map(Revision::get), Ok(1));
    assert_eq!(snapshot(&w, b).revision.get(), 1);

    let token_a2 = w.begin_input(a).expect("composition on a");
    assert!(w.cancel_input(a, token_a2));
    assert_eq!(closed(w.begin_close(a)), vec![a]);
    let reopened = open_doc(&mut w, "a");
    assert_ne!(reopened, a, "reopening mints a new open identity");
    assert_eq!(w.commit_input(a, token_a2), Err(Refusal::NoSuchTab(a)));
    assert_eq!(
        w.commit_input(reopened, token_a2),
        Err(Refusal::StaleInput(reopened))
    );
    let fresh = snapshot(&w, reopened);
    assert_eq!(fresh.revision.get(), 0);
    assert!(!fresh.dirty);
    assert!(!fresh.input_pending);
}

#[test]
fn one_save_ticket_per_tab_and_settlement_rules() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    assert_eq!(w.begin_save(a), Err(Refusal::NotDirty(a)));
    assert_eq!(edit(&mut w, a).get(), 1);
    assert_eq!(
        edit(&mut w, a).get(),
        2,
        "every edit bumps revision immediately"
    );
    let first = w.begin_save(a).expect("first ticket");
    assert_eq!(first.open, a);
    assert_eq!(first.revision.get(), 2);
    assert!(snapshot(&w, a).saving);
    assert_eq!(w.begin_save(a), Err(Refusal::AlreadySaving(first.clone())));
    assert_eq!(edit(&mut w, a).get(), 3);
    let completion = w.complete_save(first.clone(), SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::StillDirty);
    assert!(completion.close.is_none());
    let snap = snapshot(&w, a);
    assert_eq!(snap.saved_revision.get(), 2);
    assert_eq!(snap.revision.get(), 3);
    assert!(snap.dirty);
    assert!(!snap.saving);
    assert_eq!(
        w.complete_save(first.clone(), SaveOutcome::Saved).result,
        SaveResult::Stale
    );
    assert_eq!(w.cancel_save(first.clone()).result, SaveResult::Stale);

    let second = w.begin_save(a).expect("second ticket");
    assert!(
        second.number > first.number,
        "ticket numbers increase monotonically"
    );
    assert_eq!(
        w.complete_save(second, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!snapshot(&w, a).dirty);
    assert_eq!(snapshot(&w, a).saved_revision.get(), 3);
    assert_eq!(w.begin_save(a), Err(Refusal::NotDirty(a)));

    edit(&mut w, a);
    let failed = w.begin_save(a).expect("ticket to fail");
    assert_eq!(
        w.complete_save(failed.clone(), SaveOutcome::Failed).result,
        SaveResult::Failed
    );
    assert!(snapshot(&w, a).dirty);
    assert_eq!(snapshot(&w, a).saved_revision.get(), 3);
    assert_eq!(
        w.complete_save(failed, SaveOutcome::Failed).result,
        SaveResult::Stale
    );

    let cancelled = w.begin_save(a).expect("ticket to cancel");
    assert_eq!(
        w.cancel_save(cancelled.clone()).result,
        SaveResult::Cancelled
    );
    assert!(snapshot(&w, a).dirty);
    assert!(!snapshot(&w, a).saving);
    assert_eq!(
        w.complete_save(cancelled.clone(), SaveOutcome::Saved)
            .result,
        SaveResult::Stale
    );

    let retry = w.begin_save(a).expect("retry ticket");
    assert!(
        retry.number > cancelled.number,
        "retry ticket numbers keep increasing"
    );
    assert_eq!(
        w.complete_save(retry, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
}

#[test]
fn late_ticket_after_close_and_reopen_is_stale() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("ticket");
    assert!(matches!(
        w.begin_close(a),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(target), _) if target == a
    ));
    assert_eq!(w.cancel_save(ticket.clone()).result, SaveResult::Cancelled);
    let p = prompt(w.begin_close(a));
    assert_eq!(closed(answer(&mut w, &p, CloseDecision::Discard)), vec![a]);
    let reopened = open_doc(&mut w, "a");
    assert_ne!(reopened, a);
    let completion = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::Stale);
    assert!(completion.close.is_none());
    let snap = snapshot(&w, reopened);
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (0, 0));
    assert!(!snap.dirty);
}

#[test]
fn editing_during_save_keeps_tab_dirty_and_blocks_close() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let ticket = w.begin_save(a).expect("ticket");
    edit(&mut w, a);
    assert!(matches!(
        w.begin_close(a),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(target), _) if target == a
    ));
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::StillDirty
    );
    assert!(snapshot(&w, a).dirty);
    let p = prompt(w.begin_close(a));
    let ticket2 = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, a);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    edit(&mut w, a);
    let settled = w.complete_save(ticket2, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::StillDirty);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(CloseBlock::StillDirty(a), vec![]))
    );
    assert!(snapshot(&w, a).dirty);
    assert_eq!(snapshot(&w, a).revision.get(), 3);
}
