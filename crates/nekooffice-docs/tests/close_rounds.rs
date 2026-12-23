//! Close prompts, frozen batch targets and window final-review tests (NKO-102).

use nekooffice_docs::{
    ActiveView, CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt, OpenId,
    OpenResult, Page, SaveOutcome, SaveResult, TabSnapshot, Workspace, WriterFormat,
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

fn closed(progress: CloseProgress) -> Vec<OpenId> {
    match progress {
        CloseProgress::Done(closed) => closed,
        other => panic!("expected done, got {other:?}"),
    }
}

#[test]
fn closing_active_prefers_right_then_left_and_background_keeps_focus() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    let c = open_doc(&mut w, "c");
    w.activate_document(b).expect("activate b");
    assert_eq!(closed(w.begin_close(b)), vec![b]);
    assert_eq!(w.active(), ActiveView::Document(c), "right neighbour first");
    w.activate_document(a).expect("activate a");
    assert_eq!(closed(w.begin_close(a)), vec![a]);
    assert_eq!(
        w.active(),
        ActiveView::Document(c),
        "right neighbour slides left"
    );
    assert_eq!(closed(w.begin_close(c)), vec![c]);
    assert_eq!(
        w.active(),
        ActiveView::Page(Page::Home),
        "last tab returns home"
    );

    let mut left = Workspace::new();
    let x = open_doc(&mut left, "x");
    let y = open_doc(&mut left, "y");
    assert_eq!(left.active(), ActiveView::Document(y));
    assert_eq!(closed(left.begin_close(y)), vec![y]);
    assert_eq!(
        left.active(),
        ActiveView::Document(x),
        "no right neighbour falls back left"
    );
    assert!(left.snapshot(x).is_some());

    let mut bg = Workspace::new();
    let p = open_doc(&mut bg, "p");
    let q = open_doc(&mut bg, "q");
    bg.activate_document(p).expect("activate p");
    bg.show_page(Page::Templates).expect("templates");
    assert_eq!(closed(bg.begin_close(q)), vec![q]);
    assert_eq!(bg.active(), ActiveView::Page(Page::Templates));
    let r = open_doc(&mut bg, "r");
    let s = open_doc(&mut bg, "s");
    bg.activate_document(r).expect("activate r");
    assert_eq!(closed(bg.begin_close(s)), vec![s]);
    assert_eq!(
        bg.active(),
        ActiveView::Document(r),
        "background close keeps focus"
    );
    edit(&mut bg, r);
    bg.show_page(Page::Home).expect("home");
    let prompt_r = prompt(bg.begin_close(r));
    assert_eq!(bg.active(), ActiveView::Page(Page::Home));
    assert_eq!(
        closed(answer(&mut bg, &prompt_r, CloseDecision::Discard)),
        vec![r]
    );
    assert_eq!(bg.active(), ActiveView::Page(Page::Home));
    assert!(matches!(
        bg.begin_close_others(s),
        CloseProgress::Blocked(CloseBlock::NoSuchTab, closed) if closed.is_empty()
    ));
}

#[test]
fn dirty_close_prompts_cancel_discard_save_and_rejects_late_answers() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let first = prompt(w.begin_close(a));
    assert_eq!((first.target, first.title.as_str()), (a, "a"));
    assert_eq!(first.revision.get(), 1);
    match answer(&mut w, &first, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert!(closed.is_empty()),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert!(w.snapshot(a).is_some());

    let second = prompt(w.begin_close(a));
    assert_ne!(second.token, first.token, "a new round mints a fresh token");
    assert_eq!(
        w.answer_close(first.token, CloseDecision::Discard),
        CloseAnswer::StaleAnswer
    );
    assert!(
        w.snapshot(a).is_some(),
        "stale answer must not affect the round"
    );
    assert_eq!(
        closed(answer(&mut w, &second, CloseDecision::Discard)),
        vec![a]
    );
    assert!(w.snapshot(a).is_none());
    assert_eq!(w.active(), ActiveView::Page(Page::Home));
    assert_eq!(
        w.answer_close(second.token, CloseDecision::Discard),
        CloseAnswer::StaleAnswer
    );

    let b = open_doc(&mut w, "b");
    edit(&mut w, b);
    let pb = prompt(w.begin_close(b));
    let ticket = match answer(&mut w, &pb, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, b);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let failed = w.complete_save(ticket, SaveOutcome::Failed);
    assert_eq!(failed.result, SaveResult::Failed);
    assert!(matches!(
        failed.close,
        Some(CloseProgress::Blocked(CloseBlock::SaveFailed(target), _)) if target == b
    ));
    assert!(w.snapshot(b).is_some());
    let pb2 = prompt(w.begin_close(b));
    assert_ne!(pb2.token, pb.token);
    let ticket2 = match answer(&mut w, &pb2, CloseDecision::Save) {
        CloseProgress::Saving(ticket, _) => ticket,
        other => panic!("expected saving, got {other:?}"),
    };
    let done = w.complete_save(ticket2, SaveOutcome::Saved);
    assert_eq!(done.result, SaveResult::Clean);
    assert_eq!(done.close, Some(CloseProgress::Done(vec![b])));
    assert!(w.snapshot(b).is_none());
}

#[test]
fn answering_after_state_change_is_rejected_and_preserves_text() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let changed = prompt(w.begin_close(a));
    edit(&mut w, a);
    assert_eq!(
        answer(&mut w, &changed, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::Changed(a), vec![])
    );
    assert_eq!(snapshot(&w, a).revision.get(), 2);

    let b = open_doc(&mut w, "b");
    edit(&mut w, b);
    let pending = prompt(w.begin_close(b));
    let token = w.begin_input(b).expect("composition during prompt");
    assert_eq!(
        answer(&mut w, &pending, CloseDecision::Save),
        CloseProgress::Blocked(CloseBlock::InputPending(b), vec![])
    );
    assert!(snapshot(&w, b).input_pending);
    assert!(w.cancel_input(b, token));

    let round1 = prompt(w.begin_close(b));
    let round2 = prompt(w.begin_close(b));
    assert_ne!(round1.token, round2.token);
    assert_eq!(
        w.answer_close(round1.token, CloseDecision::Discard),
        CloseAnswer::StaleAnswer
    );
    assert!(w.snapshot(b).is_some());
    assert_eq!(
        closed(answer(&mut w, &round2, CloseDecision::Discard)),
        vec![b]
    );
    assert!(w.snapshot(b).is_none());
}

#[test]
fn batch_close_freezes_targets_and_stops_on_cancel_or_failure() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    let c = open_doc(&mut w, "c");
    edit(&mut w, b);
    w.activate_document(a).expect("active anchor");
    let p = prompt(w.begin_close_others(a));
    assert_eq!(p.target, b);
    let late = open_doc(&mut w, "late");
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        vec![b, c]
    );
    assert_eq!(w.active(), ActiveView::Document(late));
    assert_eq!(w.tabs().len(), 2);
    assert!(w.snapshot(a).is_some());
    assert!(w.snapshot(late).is_some());

    let mut w2 = Workspace::new();
    let x = open_doc(&mut w2, "x");
    let y = open_doc(&mut w2, "y");
    let z = open_doc(&mut w2, "z");
    edit(&mut w2, y);
    edit(&mut w2, z);
    w2.activate_document(x).expect("active x");
    let py = prompt(w2.begin_close_others(x));
    assert_eq!(py.target, y);
    let pz = prompt(answer(&mut w2, &py, CloseDecision::Discard));
    assert_eq!(pz.target, z);
    match answer(&mut w2, &pz, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert_eq!(closed, vec![y]),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert_eq!(
        w2.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![x, z]
    );
    assert_eq!(w2.active(), ActiveView::Document(x));

    let mut w3 = Workspace::new();
    let anchor = open_doc(&mut w3, "anchor");
    let clean = open_doc(&mut w3, "clean");
    let dirty = open_doc(&mut w3, "dirty");
    let later = open_doc(&mut w3, "later");
    edit(&mut w3, dirty);
    let pd = prompt(w3.begin_close_right(anchor));
    assert_eq!(
        pd.target, dirty,
        "clean neighbour closes first, then the prompt"
    );
    assert!(w3.snapshot(clean).is_none());
    let ticket = match answer(&mut w3, &pd, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, dirty);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let failed = w3.complete_save(ticket, SaveOutcome::Failed);
    assert_eq!(
        failed.close,
        Some(CloseProgress::Blocked(
            CloseBlock::SaveFailed(dirty),
            vec![clean]
        ))
    );
    assert_eq!(
        w3.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, dirty, later]
    );
}

#[test]
fn window_close_prompts_each_tab_and_rechecks_the_whole_set() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    let c = open_doc(&mut w, "c");
    edit(&mut w, b);
    edit(&mut w, c);
    w.activate_document(a).expect("active a");
    let pb = prompt(w.begin_close_window());
    assert_eq!(pb.target, b);
    assert!(
        w.snapshot(a).is_some(),
        "clean tabs wait for the final close"
    );
    let pc = prompt(answer(&mut w, &pb, CloseDecision::Discard));
    assert_eq!(pc.target, c);
    assert!(
        w.snapshot(b).is_some(),
        "confirmed discard is not closed early"
    );
    assert_eq!(
        closed(answer(&mut w, &pc, CloseDecision::Discard)),
        vec![a, b, c]
    );
    assert!(w.tabs().is_empty());
    assert_eq!(w.active(), ActiveView::Page(Page::Home));

    // Cancel after an earlier discard answer keeps every tab, dirty ones
    // included: nothing closes until the whole-set review passes.
    let mut w2 = Workspace::new();
    let a2 = open_doc(&mut w2, "a");
    let b2 = open_doc(&mut w2, "b");
    let c2 = open_doc(&mut w2, "c");
    edit(&mut w2, b2);
    edit(&mut w2, c2);
    w2.activate_document(a2).expect("active a");
    let p2 = prompt(w2.begin_close_window());
    assert_eq!(p2.target, b2);
    let p2_next = prompt(answer(&mut w2, &p2, CloseDecision::Discard));
    assert_eq!(p2_next.target, c2);
    assert!(w2.snapshot(b2).is_some());
    match answer(&mut w2, &p2_next, CloseDecision::Cancel) {
        CloseProgress::Cancelled(closed) => assert!(closed.is_empty()),
        other => panic!("expected cancelled, got {other:?}"),
    }
    assert_eq!(w2.tabs().len(), 3);
    assert!(snapshot(&w2, b2).dirty && snapshot(&w2, c2).dirty);
    assert_eq!(w2.active(), ActiveView::Document(a2));

    let mut w3 = Workspace::new();
    let a3 = open_doc(&mut w3, "a");
    let b3 = open_doc(&mut w3, "b");
    edit(&mut w3, b3);
    w3.activate_document(a3).expect("active a");
    let p3 = prompt(w3.begin_close_window());
    edit(&mut w3, a3);
    assert_eq!(
        answer(&mut w3, &p3, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::WindowRecheckFailed, vec![])
    );
    assert_eq!(w3.tabs().len(), 2);
    assert!(snapshot(&w3, a3).dirty && snapshot(&w3, b3).dirty);

    let mut w4 = Workspace::new();
    let a4 = open_doc(&mut w4, "a");
    let b4 = open_doc(&mut w4, "b");
    edit(&mut w4, b4);
    w4.activate_document(a4).expect("active a");
    let p4 = prompt(w4.begin_close_window());
    let late = open_doc(&mut w4, "late");
    assert_eq!(
        answer(&mut w4, &p4, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::WindowRecheckFailed, vec![])
    );
    assert_eq!(w4.tabs().len(), 3);
    assert_eq!(w4.active(), ActiveView::Document(late));
}

#[test]
fn saved_close_current_blocks_when_target_has_pending_input() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let p = prompt(w.begin_close(a));
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, a);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let token = w.begin_input(a).expect("composition during close save");
    let settled = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::Clean);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(CloseBlock::InputPending(a), vec![]))
    );
    assert!(snapshot(&w, a).input_pending);
    assert!(w.commit_input(a, token).is_ok());
    let snap = snapshot(&w, a);
    assert!(!snap.input_pending);
    assert!(
        snap.dirty,
        "committing the surviving preedit marks the tab dirty"
    );
    assert_eq!(snap.revision.get(), 2);
}

#[test]
fn saved_close_others_blocks_when_target_has_pending_input() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let clean = open_doc(&mut w, "clean");
    let dirty = open_doc(&mut w, "dirty");
    let tail = open_doc(&mut w, "tail");
    edit(&mut w, dirty);
    w.activate_document(dirty).expect("active dirty");
    let p = prompt(w.begin_close_others(anchor));
    assert_eq!(p.target, dirty);
    assert!(w.snapshot(clean).is_none(), "earlier frozen target closed");
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, dirty);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let token = w.begin_input(dirty).expect("composition during close save");
    let settled = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::Clean);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(
            CloseBlock::InputPending(dirty),
            vec![clean]
        ))
    );
    assert!(w.snapshot(anchor).is_some());
    assert!(w.snapshot(dirty).is_some());
    assert!(w.snapshot(tail).is_some());
    assert!(snapshot(&w, dirty).input_pending);
    assert!(w.commit_input(dirty, token).is_ok());
    assert!(snapshot(&w, dirty).dirty);
}

#[test]
fn saved_close_right_blocks_when_target_has_pending_input() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let clean = open_doc(&mut w, "clean");
    let dirty = open_doc(&mut w, "dirty");
    let tail = open_doc(&mut w, "tail");
    edit(&mut w, dirty);
    w.activate_document(dirty).expect("active dirty");
    let p = prompt(w.begin_close_right(anchor));
    assert_eq!(p.target, dirty);
    assert!(w.snapshot(clean).is_none());
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, dirty);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let token = w.begin_input(dirty).expect("composition during close save");
    let settled = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::Clean);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(
            CloseBlock::InputPending(dirty),
            vec![clean]
        ))
    );
    assert!(w.snapshot(dirty).is_some());
    assert!(w.snapshot(tail).is_some());
    assert!(snapshot(&w, dirty).input_pending);
    assert!(w.commit_input(dirty, token).is_ok());
    assert!(snapshot(&w, dirty).dirty);
}

#[test]
fn saved_window_close_keeps_pending_input_and_final_review() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, b);
    w.activate_document(b).expect("active b");
    let p = prompt(w.begin_close_window());
    assert_eq!(p.target, b);
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, b);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let token = w.begin_input(b).expect("composition during close save");
    let settled = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(settled.result, SaveResult::Clean);
    assert_eq!(
        settled.close,
        Some(CloseProgress::Blocked(CloseBlock::InputPending(b), vec![]))
    );
    assert!(w.snapshot(a).is_some());
    assert!(w.snapshot(b).is_some());
    assert!(snapshot(&w, b).input_pending);
    assert!(w.commit_input(b, token).is_ok());
    assert!(snapshot(&w, b).dirty);
}

#[test]
fn independent_save_before_close_answer_satisfies_save_decision() {
    // Single close: an independent successful save already made the frozen
    // target clean, so Save must close it instead of reporting Changed.
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let p = prompt(w.begin_close(a));
    let ticket = w.begin_save(a).expect("independent save begins");
    let saved = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(saved.result, SaveResult::Clean);
    assert_eq!(saved.close, None);
    assert_eq!(closed(answer(&mut w, &p, CloseDecision::Save)), vec![a]);
    assert!(w.snapshot(a).is_none());
    assert_eq!(w.active(), ActiveView::Page(Page::Home));

    // Close-right removes only the frozen target after its clean neighbour.
    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let clean = open_doc(&mut right, "clean");
    let dirty = open_doc(&mut right, "dirty");
    edit(&mut right, dirty);
    let pr = prompt(right.begin_close_right(anchor));
    assert_eq!(pr.target, dirty);
    assert!(right.snapshot(clean).is_none());
    let ticket = right.begin_save(dirty).expect("independent save begins");
    assert_eq!(
        right.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        closed(answer(&mut right, &pr, CloseDecision::Save)),
        vec![clean, dirty]
    );
    assert_eq!(
        right.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor]
    );

    // Close-others removes the clean target and still closes the remaining
    // frozen clean tabs.
    let mut batch = Workspace::new();
    let anchor = open_doc(&mut batch, "anchor");
    let dirty = open_doc(&mut batch, "dirty");
    let tail = open_doc(&mut batch, "tail");
    edit(&mut batch, dirty);
    batch.activate_document(anchor).expect("active anchor");
    let pb = prompt(batch.begin_close_others(anchor));
    assert_eq!(pb.target, dirty);
    let ticket = batch.begin_save(dirty).expect("independent save begins");
    assert_eq!(
        batch.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        closed(answer(&mut batch, &pb, CloseDecision::Save)),
        vec![dirty, tail]
    );
    assert_eq!(
        batch.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor]
    );

    // Window close advances past the clean target and still passes the final
    // whole-window recheck.
    let mut win = Workspace::new();
    let clean = open_doc(&mut win, "clean");
    let dirty = open_doc(&mut win, "dirty");
    edit(&mut win, dirty);
    win.activate_document(clean).expect("active clean");
    let pw = prompt(win.begin_close_window());
    assert_eq!(pw.target, dirty);
    let ticket = win.begin_save(dirty).expect("independent save begins");
    assert_eq!(
        win.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(
        closed(answer(&mut win, &pw, CloseDecision::Save)),
        vec![clean, dirty]
    );
    assert!(win.tabs().is_empty());
    assert_eq!(win.active(), ActiveView::Page(Page::Home));
}

fn live_prompt_with_absent_id() -> (Workspace, ClosePrompt, OpenId) {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    let absent = open_doc(&mut w, "absent");
    assert_eq!(closed(w.begin_close(absent)), vec![absent]);
    let p = prompt(w.begin_close(a));
    (w, p, absent)
}

#[test]
fn invalid_close_requests_keep_the_live_prompt_round() {
    let (mut w, p, absent) = live_prompt_with_absent_id();
    assert_eq!(
        w.begin_close(absent),
        CloseProgress::Blocked(CloseBlock::NoSuchTab, vec![])
    );
    let target = p.target;
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        vec![target]
    );
    assert!(w.tabs().is_empty());

    let (mut w, p, absent) = live_prompt_with_absent_id();
    assert_eq!(
        w.begin_close_others(absent),
        CloseProgress::Blocked(CloseBlock::NoSuchTab, vec![])
    );
    let target = p.target;
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        vec![target]
    );
    assert!(w.tabs().is_empty());

    let (mut w, p, absent) = live_prompt_with_absent_id();
    assert_eq!(
        w.begin_close_right(absent),
        CloseProgress::Blocked(CloseBlock::NoSuchTab, vec![])
    );
    let target = p.target;
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        vec![target]
    );
    assert!(w.tabs().is_empty());
}

fn assert_prompt_survives_pending_input(
    mut w: Workspace,
    initial: impl FnOnce(&mut Workspace) -> CloseProgress,
    retry: impl FnOnce(&mut Workspace) -> CloseProgress,
    expected_closed: &[OpenId],
) {
    let p = prompt(initial(&mut w));
    assert_eq!(w.active(), ActiveView::Document(p.target));
    let input = w.begin_input(p.target).expect("composition starts");
    assert_eq!(
        retry(&mut w),
        CloseProgress::Blocked(CloseBlock::InputPending(p.target), vec![])
    );
    assert!(w.cancel_input(p.target, input));
    assert_eq!(
        closed(answer(&mut w, &p, CloseDecision::Discard)),
        expected_closed.to_vec()
    );
}

#[test]
fn pending_input_close_attempts_keep_the_live_prompt_round() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    edit(&mut w, a);
    assert_prompt_survives_pending_input(w, |w| w.begin_close(a), |w| w.begin_close(a), &[a]);

    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let dirty = open_doc(&mut w, "dirty");
    edit(&mut w, dirty);
    assert_prompt_survives_pending_input(
        w,
        |w| w.begin_close_others(anchor),
        |w| w.begin_close_others(anchor),
        &[dirty],
    );

    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let dirty = open_doc(&mut w, "dirty");
    edit(&mut w, dirty);
    assert_prompt_survives_pending_input(
        w,
        |w| w.begin_close_right(anchor),
        |w| w.begin_close_right(anchor),
        &[dirty],
    );

    let mut w = Workspace::new();
    let only = open_doc(&mut w, "only");
    edit(&mut w, only);
    assert_prompt_survives_pending_input(
        w,
        |w| w.begin_close_window(),
        |w| w.begin_close_window(),
        &[only],
    );
}

#[test]
fn window_close_reports_tab_with_save_in_flight() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, a);
    edit(&mut w, b);
    w.activate_document(a).expect("active a");
    let pa = prompt(w.begin_close_window());
    assert_eq!(pa.target, a);
    let pb = prompt(answer(&mut w, &pa, CloseDecision::Discard));
    assert_eq!(pb.target, b);
    let ticket = w.begin_save(a).expect("independent save starts");
    assert_eq!(
        answer(&mut w, &pb, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(a), vec![])
    );
    assert_eq!(w.tabs().len(), 2);
    assert!(snapshot(&w, a).saving && snapshot(&w, b).dirty);
    assert_eq!(w.complete_save(ticket, SaveOutcome::Saved).close, None);
}

#[test]
fn window_close_save_paths_and_pending_input_recheck() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    edit(&mut w, b);
    w.activate_document(a).expect("active a");
    let p = prompt(w.begin_close_window());
    let ticket = match answer(&mut w, &p, CloseDecision::Save) {
        CloseProgress::Saving(ticket, target) => {
            assert_eq!(target, b);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let done = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(done.result, SaveResult::Clean);
    assert_eq!(done.close, Some(CloseProgress::Done(vec![a, b])));
    assert!(w.tabs().is_empty());

    let mut w2 = Workspace::new();
    let a2 = open_doc(&mut w2, "a");
    let b2 = open_doc(&mut w2, "b");
    edit(&mut w2, b2);
    w2.activate_document(a2).expect("active a");
    let p2 = prompt(w2.begin_close_window());
    let ticket2 = match answer(&mut w2, &p2, CloseDecision::Save) {
        CloseProgress::Saving(ticket, _) => ticket,
        other => panic!("expected saving, got {other:?}"),
    };
    let failed = w2.complete_save(ticket2, SaveOutcome::Failed);
    assert_eq!(
        failed.close,
        Some(CloseProgress::Blocked(CloseBlock::SaveFailed(b2), vec![]))
    );
    assert_eq!(w2.tabs().len(), 2);

    let mut w3 = Workspace::new();
    let a3 = open_doc(&mut w3, "a");
    let b3 = open_doc(&mut w3, "b");
    edit(&mut w3, b3);
    w3.activate_document(a3).expect("active a");
    let p3 = prompt(w3.begin_close_window());
    let token = w3.begin_input(a3).expect("background composition");
    assert_eq!(
        answer(&mut w3, &p3, CloseDecision::Discard),
        CloseProgress::Blocked(CloseBlock::InputPending(a3), vec![])
    );
    assert_eq!(w3.tabs().len(), 2);
    assert!(snapshot(&w3, a3).input_pending);
    assert!(w3.cancel_input(a3, token));

    let mut w4 = Workspace::new();
    let only = open_doc(&mut w4, "only");
    edit(&mut w4, only);
    let in_flight = w4.begin_save(only).expect("save in flight");
    assert!(matches!(
        w4.begin_close_window(),
        CloseProgress::Blocked(CloseBlock::SaveInFlight(target), _) if target == only
    ));
    assert_eq!(
        w4.complete_save(in_flight, SaveOutcome::Cancelled).result,
        SaveResult::Cancelled
    );
}
