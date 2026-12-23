//! Reconcile-lock races during frozen close rounds (NKO-102).
//!
//! A tab locked by `SaveOutcome::Unknown` gates every later close decision in
//! the same frozen set, but an explicit Cancel must still end the round
//! without touching locked or unclosed tabs.

use nekooffice_docs::{
    CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt, OpenId, OpenResult,
    SaveOutcome, SaveResult, TabSnapshot, Workspace, WriterFormat,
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

fn edit(w: &mut Workspace, open: OpenId) {
    w.edit(open).expect("edit accepted");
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

#[test]
fn locked_frozen_target_blocks_close_set_before_removing_any_target() {
    // Close-others: the clean target closed when the round started stays
    // closed, but the prompted target must not be removed once a later frozen
    // target enters the reconcile lock during the live prompt.
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let clean = open_doc(&mut w, "clean");
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    edit(&mut w, b);
    w.activate_document(anchor).expect("active anchor");
    let p = prompt(w.begin_close_others(anchor));
    assert_eq!(p.target, a);
    assert!(
        w.snapshot(clean).is_none(),
        "clean target closed before the prompt"
    );
    let ticket = w
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(b), vec![clean])
    );
    assert!(snapshot(&w, a).dirty, "prompted target must remain open");
    assert!(snapshot(&w, b).reconciling);
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b]
    );

    // Close-right: Discard must not remove the prompted target either.
    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let a = open_doc(&mut right, "a");
    let b = open_doc(&mut right, "b");
    edit(&mut right, a);
    edit(&mut right, b);
    let p = prompt(right.begin_close_right(anchor));
    assert_eq!(p.target, a);
    let ticket = right
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        right.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert_eq!(
        answer(&mut right, &p, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(b), vec![])
    );
    assert!(snapshot(&right, a).dirty);
    assert!(snapshot(&right, b).reconciling);
    assert_eq!(
        right.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b]
    );

    // Window: answering one prompt while another frozen target is locked
    // blocks the whole set without closing or clearing any tab.
    let mut window = Workspace::new();
    let a = open_doc(&mut window, "a");
    let b = open_doc(&mut window, "b");
    edit(&mut window, a);
    edit(&mut window, b);
    let p = prompt(window.begin_close_window());
    assert_eq!(p.target, a);
    let ticket = window
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        window.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert_eq!(
        answer(&mut window, &p, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(b), vec![])
    );
    assert_eq!(window.tabs().len(), 2);
    assert!(snapshot(&window, a).dirty);
    assert!(snapshot(&window, b).reconciling);
}

#[test]
fn cancel_on_live_prompt_keeps_unclosed_and_locked_tabs() {
    // Close-others: the clean target left when the round started, but Cancel
    // must not remove the prompted dirty target or disturb the locked target
    // that joined the frozen set's reconcile lock during the live prompt.
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let clean = open_doc(&mut w, "clean");
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    edit(&mut w, b);
    w.activate_document(anchor).expect("active anchor");
    let p = prompt(w.begin_close_others(anchor));
    assert_eq!(p.target, a);
    assert!(
        w.snapshot(clean).is_none(),
        "clean target closed before the prompt"
    );
    let ticket = w
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    match answer(&mut w, &p, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert_eq!(closed, vec![clean]),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b],
        "cancel keeps every unclosed tab"
    );
    assert!(snapshot(&w, a).dirty, "prompted target stays dirty");
    let b_snap = snapshot(&w, b);
    assert!(b_snap.reconciling, "locked target keeps its reconcile lock");
    assert!(b_snap.dirty, "locked target keeps its unsaved revision");

    // Close-right: same cancellation contract with a clean neighbour already
    // closed.
    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let clean = open_doc(&mut right, "clean");
    let a = open_doc(&mut right, "a");
    let b = open_doc(&mut right, "b");
    edit(&mut right, a);
    edit(&mut right, b);
    let p = prompt(right.begin_close_right(anchor));
    assert_eq!(p.target, a);
    assert!(right.snapshot(clean).is_none());
    let ticket = right
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        right.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    match answer(&mut right, &p, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert_eq!(closed, vec![clean]),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert_eq!(
        right.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b]
    );
    assert!(snapshot(&right, a).dirty);
    assert!(snapshot(&right, b).reconciling);
    assert!(snapshot(&right, b).dirty);

    // Window: cancel closes nothing, and the locked target stays open.
    let mut window = Workspace::new();
    let a = open_doc(&mut window, "a");
    let b = open_doc(&mut window, "b");
    edit(&mut window, a);
    edit(&mut window, b);
    let p = prompt(window.begin_close_window());
    assert_eq!(p.target, a);
    let ticket = window
        .begin_save(b)
        .expect("independent save starts during prompt");
    assert_eq!(
        window.complete_save(ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    match answer(&mut window, &p, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert!(closed.is_empty()),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert_eq!(window.tabs().len(), 2);
    assert!(snapshot(&window, a).dirty);
    assert!(snapshot(&window, b).reconciling);
    assert!(snapshot(&window, b).dirty);
    assert!(window.snapshot(b).is_some(), "locked target stays open");
}

#[test]
fn clean_close_save_settlement_blocks_before_removing_with_locked_target() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    edit(&mut w, b);
    let p = prompt(w.begin_close_right(anchor));
    assert_eq!(p.target, a);
    let close_ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, a);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let other_ticket = w
        .begin_save(b)
        .expect("independent save starts while the close save is in flight");
    assert_eq!(
        w.complete_save(other_ticket, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    let settled = w.complete_save(close_ticket, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::Clean);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(
            CloseBlock::ReconcileLocked(b),
            vec![]
        ))
    );
    let a_snap = snapshot(&w, a);
    assert!(!a_snap.dirty, "clean target keeps its saved state");
    assert!(snapshot(&w, b).reconciling);
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b]
    );
}

#[test]
fn clean_target_save_answer_blocks_before_removing_with_locked_target() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    edit(&mut w, b);
    let p = prompt(w.begin_close_right(anchor));
    assert_eq!(p.target, a);
    let saved_a = w.begin_save(a).expect("independent save makes a clean");
    assert_eq!(
        w.complete_save(saved_a, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let locked_b = w.begin_save(b).expect("independent save locks b");
    assert_eq!(
        w.complete_save(locked_b, SaveOutcome::Unknown).result,
        SaveResult::Unknown
    );
    assert_eq!(
        answer(&mut w, &p, CloseDecision::Save),
        CloseProgress::Blocked(CloseBlock::ReconcileLocked(b), vec![])
    );
    assert!(!snapshot(&w, a).dirty);
    assert!(snapshot(&w, b).reconciling);
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b]
    );
}
