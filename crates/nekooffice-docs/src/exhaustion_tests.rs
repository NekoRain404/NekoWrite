//! Boundary regressions for sequence and revision exhaustion (NKO-102).
//!
//! These unit tests inject a near-maximum counter/revision through crate-private
//! state; public construction of `OpenId`, `InputToken` and `SaveTicket` stays
//! impossible so exhaustion cannot be used to forge identities or receipts.

use crate::{
    ActiveView, CloseAnswer, CloseBlock, CloseDecision, CloseProgress, OpenId, OpenResult,
    OwnerGeneration, Page, Refusal, Revision, SaveOutcome, SaveResult, Workspace, WriterFormat,
};

fn open_doc(w: &mut Workspace, id: &str) -> OpenId {
    match w.open_document(id, id, WriterFormat::Doc) {
        OpenResult::Opened(open) => {
            w.bind_save_target(open, format!("target-{id}"))
                .expect("test save target binds");
            open
        }
        other => panic!("expected opened tab, got {other:?}"),
    }
}

#[test]
fn exhausted_sequence_refuses_new_ids_tokens_tickets_and_prompts() {
    let mut w = Workspace::new();
    let existing = open_doc(&mut w, "existing");
    w.edit(existing).expect("edit accepted");
    w.show_page(Page::Home).expect("home page");
    let live = match w.begin_close(existing) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };

    w.seq = u64::MAX;
    assert_eq!(
        w.open_document("new", "new", WriterFormat::Doc),
        OpenResult::IdentityExhausted
    );
    assert_eq!(
        w.new_document("new-2", "new-2", WriterFormat::Tex),
        OpenResult::IdentityExhausted
    );
    assert_eq!(w.tabs().len(), 1);
    assert_eq!(w.active(), ActiveView::Page(Page::Home));
    assert_eq!(w.begin_input(existing), Err(Refusal::IdentityExhausted));
    assert_eq!(w.begin_save(existing), Err(Refusal::IdentityExhausted));
    assert_eq!(
        w.begin_close(existing),
        CloseProgress::Blocked(CloseBlock::IdentityExhausted, vec![])
    );
    assert!(
        w.round.is_some(),
        "a blocked close request must keep the live prompt round"
    );
    assert_eq!(
        w.answer_close(live.token, CloseDecision::Cancel),
        CloseAnswer::Progress(CloseProgress::Cancelled(vec![]))
    );
    assert!(w.round.is_none());
    assert_eq!(w.seq, u64::MAX, "exhaustion must not wrap the counter");

    let snap = w.snapshot(existing).expect("existing tab remains");
    assert!(!snap.input_pending);
    assert!(!snap.saving);
    assert!(snap.dirty);
    assert_eq!(snap.revision.get(), 1);
    assert_eq!(w.activate_document(existing), Ok(()));
}

#[test]
fn save_ticket_numbers_saturate_at_max_without_wrapping() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    w.edit(a).expect("edit accepted");
    w.seq = u64::MAX - 1;

    let ticket = w.begin_save(a).expect("last ticket number is still valid");
    assert_eq!(ticket.number, u64::MAX);
    assert_eq!(ticket.revision.get(), 1);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );

    w.edit(a).expect("edit accepted");
    assert_eq!(w.begin_save(a), Err(Refusal::IdentityExhausted));
    assert_eq!(w.seq, u64::MAX);
    assert!(!w.snapshot(a).expect("tab remains").saving);
}

#[test]
fn exhausted_sequence_blocks_save_answer_with_identity_exhausted() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    w.edit(a).expect("edit accepted");
    let prompt = match w.begin_close(a) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };

    w.seq = u64::MAX;
    assert_eq!(
        w.answer_close(prompt.token, CloseDecision::Save),
        CloseAnswer::Progress(CloseProgress::Blocked(
            CloseBlock::IdentityExhausted,
            vec![]
        ))
    );
    assert!(
        w.round.is_some(),
        "a failed ticket mint must keep the prompt round live"
    );
    let snap = w.snapshot(a).expect("tab remains open");
    assert!(snap.dirty);
    assert!(!snap.saving);
    assert_eq!(snap.revision.get(), 1);
    assert_eq!(
        w.answer_close(prompt.token, CloseDecision::Discard),
        CloseAnswer::Progress(CloseProgress::Done(vec![a]))
    );
    assert!(w.snapshot(a).is_none());
    assert_eq!(w.seq, u64::MAX);
}

#[test]
fn revision_exhaustion_refuses_edit_and_commit_without_mutating() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    w.tabs[0].revision = Revision(u64::MAX - 1);
    w.tabs[0].saved_revision = Revision(u64::MAX - 1);

    assert_eq!(w.edit(a), Ok(Revision(u64::MAX)));
    assert!(w.snapshot(a).expect("tab remains").dirty);
    assert_eq!(w.edit(a), Err(Refusal::RevisionExhausted(a)));
    let snap = w.snapshot(a).expect("tab remains");
    assert_eq!(snap.revision.get(), u64::MAX);
    assert!(snap.dirty);

    let token = w.begin_input(a).expect("composition starts");
    assert_eq!(w.commit_input(a, token), Err(Refusal::RevisionExhausted(a)));
    let snap = w.snapshot(a).expect("tab remains");
    assert!(
        snap.input_pending,
        "exhaustion keeps the composition pending instead of dropping preedit"
    );
    assert_eq!(snap.revision.get(), u64::MAX);
    assert!(w.cancel_input(a, token));
    assert!(!w.snapshot(a).expect("tab remains").input_pending);

    let ticket = w
        .begin_save(a)
        .expect("dirty tab can save captured revision");
    assert_eq!(ticket.revision.get(), u64::MAX);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!w.snapshot(a).expect("tab remains").dirty);
}

#[test]
fn owner_generation_advance_is_checked_and_atomic_on_exhaustion() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    w.tabs[0].owner = OwnerGeneration(u64::MAX - 1);
    w.tabs[0].revision = Revision(7);
    w.tabs[0].saved_revision = Revision(7);
    assert_eq!(
        w.advance_owner_generation(a).map(OwnerGeneration::get),
        Ok(u64::MAX)
    );
    let before = w.snapshot(a).expect("tab remains");
    assert_eq!(before.owner.get(), u64::MAX);
    assert_eq!((before.revision.get(), before.saved_revision.get()), (7, 7));
    assert!(before.target.is_some());
    assert!(!before.dirty && !before.input_pending && !before.saving && !before.reconciling);
    assert_eq!(
        w.advance_owner_generation(a),
        Err(Refusal::OwnerGenerationExhausted(a))
    );
    assert_eq!(
        w.snapshot(a).expect("tab remains"),
        before,
        "exhaustion rejects atomically without changing any tab state"
    );
    assert_eq!(w.tabs[0].owner.get(), u64::MAX);
}

#[test]
fn exhausted_sequence_preflights_all_dirty_close_prompts_atomically() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    w.edit(a).expect("edit accepted");
    w.edit(b).expect("edit accepted");
    w.activate_document(anchor).expect("anchor active");
    w.seq = u64::MAX - 1;

    assert_eq!(
        w.begin_close_others(anchor),
        CloseProgress::Blocked(CloseBlock::IdentityExhausted, vec![])
    );
    assert!(w.round.is_none(), "blocked preflight installs no round");
    assert_eq!(w.seq, u64::MAX - 1, "preflight must not consume a token");
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, a, b],
        "no target may be removed or marked closed"
    );
    assert!(w.snapshot(a).expect("a remains").dirty);
    assert!(w.snapshot(b).expect("b remains").dirty);

    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let x = open_doc(&mut right, "x");
    let y = open_doc(&mut right, "y");
    right.edit(x).expect("edit accepted");
    right.edit(y).expect("edit accepted");
    right.seq = u64::MAX - 1;
    assert_eq!(
        right.begin_close_right(anchor),
        CloseProgress::Blocked(CloseBlock::IdentityExhausted, vec![])
    );
    assert_eq!(
        right.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor, x, y]
    );
    assert!(right.snapshot(x).expect("x remains").dirty);
    assert!(right.snapshot(y).expect("y remains").dirty);
}

#[test]
fn exhausted_multi_target_close_keeps_live_prompt_round() {
    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let live = open_doc(&mut w, "live");
    let tail = open_doc(&mut w, "tail");
    w.edit(live).expect("edit accepted");
    w.edit(tail).expect("edit accepted");
    w.activate_document(anchor).expect("anchor active");
    let live_prompt = match w.begin_close(live) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    w.seq = u64::MAX - 1;

    assert_eq!(
        w.begin_close_others(anchor),
        CloseProgress::Blocked(CloseBlock::IdentityExhausted, vec![])
    );
    assert!(w.round.is_some(), "the live prompt round must survive");
    assert_eq!(w.tabs().len(), 3);
    assert_eq!(
        w.answer_close(live_prompt.token, CloseDecision::Cancel),
        CloseAnswer::Progress(CloseProgress::Cancelled(vec![]))
    );
    assert!(w.round.is_none());
}

#[test]
fn exhausted_sequence_allows_single_prompt_and_tokenless_clean_close() {
    let mut w = Workspace::new();
    let a = open_doc(&mut w, "a");
    w.edit(a).expect("edit accepted");
    w.seq = u64::MAX - 1;
    let prompt = match w.begin_close(a) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(w.seq, u64::MAX, "the single prompt consumed the last token");
    assert_eq!(
        w.answer_close(prompt.token, CloseDecision::Discard),
        CloseAnswer::Progress(CloseProgress::Done(vec![a]))
    );

    let mut clean = Workspace::new();
    let c = open_doc(&mut clean, "c");
    clean.seq = u64::MAX;
    assert_eq!(clean.begin_close(c), CloseProgress::Done(vec![c]));
    assert_eq!(clean.seq, u64::MAX);
}

#[test]
fn exhausted_sequence_allows_clean_plus_dirty_frozen_set_with_one_prompt() {
    // Prompt tokens are minted only for dirty targets, so a frozen set with
    // one dirty target needs a single token: seq = u64::MAX - 1 must start
    // the round normally instead of reporting exhaustion.

    let mut w = Workspace::new();
    let anchor = open_doc(&mut w, "anchor");
    let clean = open_doc(&mut w, "clean");
    let dirty = open_doc(&mut w, "dirty");
    w.edit(dirty).expect("edit accepted");
    w.activate_document(anchor).expect("anchor active");
    w.seq = u64::MAX - 1;
    let prompt = match w.begin_close_others(anchor) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(prompt.target, dirty);
    assert_eq!(w.seq, u64::MAX, "the single prompt consumed the last token");
    assert!(
        w.snapshot(clean).is_none(),
        "clean target closed without a token"
    );
    assert_eq!(
        w.answer_close(prompt.token, CloseDecision::Discard),
        CloseAnswer::Progress(CloseProgress::Done(vec![clean, dirty]))
    );
    assert_eq!(
        w.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor]
    );

    let mut right = Workspace::new();
    let anchor = open_doc(&mut right, "anchor");
    let clean = open_doc(&mut right, "clean");
    let dirty = open_doc(&mut right, "dirty");
    right.edit(dirty).expect("edit accepted");
    right.seq = u64::MAX - 1;
    let prompt = match right.begin_close_right(anchor) {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(prompt.target, dirty);
    assert_eq!(right.seq, u64::MAX);
    assert_eq!(
        right.answer_close(prompt.token, CloseDecision::Discard),
        CloseAnswer::Progress(CloseProgress::Done(vec![clean, dirty]))
    );
    assert_eq!(
        right.tabs().iter().map(|tab| tab.open).collect::<Vec<_>>(),
        vec![anchor]
    );

    let mut window = Workspace::new();
    let clean = open_doc(&mut window, "clean");
    let dirty = open_doc(&mut window, "dirty");
    window.edit(dirty).expect("edit accepted");
    window.activate_document(clean).expect("clean active");
    window.seq = u64::MAX - 1;
    let prompt = match window.begin_close_window() {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(prompt.target, dirty);
    assert_eq!(window.seq, u64::MAX);
    assert_eq!(
        window.answer_close(prompt.token, CloseDecision::Discard),
        CloseAnswer::Progress(CloseProgress::Done(vec![clean, dirty]))
    );
    assert!(window.tabs().is_empty());
}

#[test]
fn exhausted_sequence_refuses_first_save_without_binding_or_in_flight() {
    let mut w = Workspace::new();
    let a = match w.open_document("first", "first", WriterFormat::Md) {
        OpenResult::Opened(open) => open,
        other => panic!("expected opened tab, got {other:?}"),
    };
    w.seq = u64::MAX;

    assert_eq!(
        w.begin_save_to_new_target(a, "first-target"),
        Err(Refusal::IdentityExhausted)
    );
    let snap = w.snapshot(a).expect("tab remains");
    assert_eq!(snap.target, None);
    assert!(!snap.saving);
    assert!(!snap.reconciling);
    assert!(!snap.dirty);
    assert_eq!(w.seq, u64::MAX, "exhaustion must not wrap or consume");

    w.edit(a).expect("edit accepted");
    assert_eq!(
        w.begin_save_to_new_target(a, "second-target"),
        Err(Refusal::IdentityExhausted)
    );
    let snap = w.snapshot(a).expect("tab remains");
    assert_eq!(snap.target, None);
    assert!(!snap.saving);
    assert!(snap.dirty);
    assert_eq!(w.seq, u64::MAX);
}
