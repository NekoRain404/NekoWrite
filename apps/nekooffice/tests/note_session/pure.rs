//! Pure session transitions: explicit stale generation/open/token/prompt
//! answers return errors without mutating accepted text or live prompts.

use nekooffice_app::note::{
    CompositionOutcome, EditOutcome, NoteError, NoteKind, NoteSeed, NoteSession,
};
use nekooffice_docs::{CloseBlock, CloseDecision, CloseProgress, OpenId, Page};

fn dirty_note(session: &mut NoteSession, kind: NoteKind, text: &str) -> OpenId {
    let open = session.new_note(kind).expect("new note");
    let generation = session.mount_editor(open).expect("mount editor");
    let outcome = session
        .edit_from_editor(open, generation, None, text)
        .expect("edit accepted");
    assert!(matches!(outcome, EditOutcome::Applied { .. }));
    open
}

#[test]
fn new_notes_keep_distinct_ids_display_numbers_and_do_not_reuse_closed_numbers() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first md");
    let second = session.new_note(NoteKind::Md).expect("second md");
    assert_ne!(first, second);
    let view = session.view();
    assert_eq!(view.tabs.len(), 2);
    assert_eq!(view.tabs[0].display, 1);
    assert_eq!(view.tabs[1].display, 2);
    assert_eq!(view.tabs[0].title, "Untitled MD");
    assert_eq!(view.tabs[1].title, "Untitled MD");

    let clean_close = session.begin_close_tab(first).expect("close clean tab");
    assert!(matches!(clean_close, CloseProgress::Done(_)));
    assert_eq!(session.view().tabs.len(), 1);
    assert_eq!(session.view().tabs[0].display, 2);
    let third = session.new_note(NoteKind::Mdx).expect("third mdx");
    assert_ne!(third, first);
    let view = session.view();
    assert_eq!(view.tabs.len(), 2);
    assert_eq!(view.tabs[1].display, 3);
    assert_eq!(view.tabs[1].title, "Untitled MDX");
    assert_eq!(
        session.edit_from_editor(first, 1, None, "stale"),
        Err(NoteError::StaleEditor)
    );
}

#[test]
fn stale_generation_and_open_do_not_change_any_tab() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = dirty_note(&mut session, NoteKind::Md, "first");
    let first_generation = 1;
    let first_revision = session
        .view()
        .tabs
        .iter()
        .find(|tab| tab.open == first)
        .unwrap()
        .revision;
    let second = dirty_note(&mut session, NoteKind::Mdx, "second");
    let second_revision = session
        .view()
        .tabs
        .iter()
        .find(|tab| tab.open == second)
        .unwrap()
        .revision;
    assert_eq!(
        session.edit_from_editor(first, first_generation, None, "stale open"),
        Err(NoteError::StaleEditor)
    );
    session.activate(first).expect("activate first");
    let fresh = session.mount_editor(first).expect("remount first");
    assert!(fresh > first_generation);
    assert_eq!(
        session.edit_from_editor(first, first_generation, None, "stale gen"),
        Err(NoteError::StaleEditor)
    );
    let view = session.view();
    assert_eq!(
        view.tabs
            .iter()
            .find(|tab| tab.open == first)
            .unwrap()
            .revision,
        first_revision
    );
    assert_eq!(
        view.tabs
            .iter()
            .find(|tab| tab.open == second)
            .unwrap()
            .revision,
        second_revision
    );
    assert_eq!(view.active_doc.expect("first active").body, "first");
}

#[test]
fn same_value_and_stale_input_rules_keep_body_and_pending_token() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("new note");
    let generation = session.mount_editor(open).expect("mount");
    assert_eq!(
        session
            .edit_from_editor(open, generation, None, "")
            .expect("same empty body"),
        EditOutcome::Unchanged
    );
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 0);

    let token = match session
        .composition_started(open, generation)
        .expect("composition begins")
    {
        CompositionOutcome::Started(token) => token,
        other => panic!("expected started, got {other:?}"),
    };
    assert_eq!(
        session
            .edit_from_editor(open, generation, Some(token), "")
            .expect("pending same value"),
        EditOutcome::Unchanged
    );
    assert_eq!(session.pending_token(open), Some(token));
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 0);
    assert_eq!(
        session.new_note(NoteKind::Mdx),
        Err(NoteError::InputPending(open))
    );
    assert_eq!(
        session.show_page(Page::Templates),
        Err(NoteError::InputPending(open))
    );
    assert_eq!(
        session.composition_ended(open, generation, None),
        Err(NoteError::StaleInput(open))
    );
    assert_eq!(session.pending_token(open), Some(token));
    assert_eq!(
        session.edit_from_editor(open, generation, None, "typed"),
        Err(NoteError::StaleInput(open))
    );
    assert_eq!(session.pending_token(open), Some(token));
    assert_eq!(
        session.composition_ended(open, generation, Some(token)),
        Ok(CompositionOutcome::Cancelled)
    );
    assert_eq!(session.pending_token(open), None);
    assert_eq!(session.view().active_doc.unwrap().body, "");

    let applied = session
        .edit_from_editor(open, generation, None, "accepted")
        .expect("edit accepted");
    assert!(matches!(
        applied,
        EditOutcome::Applied {
            committed_input: false,
            ..
        }
    ));
    assert_eq!(revision_of(&session), 1);
    assert_eq!(
        session
            .edit_from_editor(open, generation, None, "accepted")
            .expect("same value"),
        EditOutcome::Unchanged
    );
    assert_eq!(revision_of(&session), 1);
    assert_eq!(
        session.edit_from_editor(open, generation, Some(token), "stale token"),
        Err(NoteError::StaleInput(open))
    );
    assert_eq!(session.view().active_doc.unwrap().body, "accepted");
    assert_eq!(revision_of(&session), 1);
}

fn revision_of(session: &NoteSession) -> u64 {
    session
        .view()
        .active_doc
        .expect("active doc")
        .revision
        .get()
}

#[test]
fn stale_prompt_answer_keeps_live_prompt_sources_and_save_is_blocked() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = dirty_note(&mut session, NoteKind::Md, "one");
    let second = dirty_note(&mut session, NoteKind::Mdx, "two");
    let first_revision = revision_of_tab(&session, first);
    let second_revision = revision_of_tab(&session, second);
    let first_prompt = match session.begin_close_window().expect("window close") {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    let second_prompt = match session
        .answer_prompt(first_prompt.token, CloseDecision::Discard)
        .expect("intermediate discard")
    {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected next prompt, got {other:?}"),
    };
    assert_ne!(first_prompt.token, second_prompt.token);
    assert_eq!(
        session.answer_prompt(first_prompt.token, CloseDecision::Discard),
        Err(NoteError::StaleAnswer)
    );
    let live = session.view().prompt.expect("live prompt survives");
    assert_eq!(live.token, second_prompt.token);
    assert_eq!(live.target, second);
    assert!(live.window);
    let view = session.view();
    assert_eq!(view.tabs.len(), 2);
    assert_eq!(revision_of_tab(&session, first), first_revision);
    assert_eq!(revision_of_tab(&session, second), second_revision);

    let blocked = session
        .answer_prompt(second_prompt.token, CloseDecision::Save)
        .expect("save answer blocked");
    assert!(matches!(
        blocked,
        CloseProgress::Blocked(CloseBlock::NoSaveTarget(open), _) if open == second
    ));
    assert_eq!(
        session.view().prompt.expect("save keeps prompt").token,
        second_prompt.token
    );
    assert_eq!(session.view().tabs.len(), 2);
    assert!(session.view().tabs.iter().all(|tab| tab.dirty));
    assert_eq!(revision_of_tab(&session, first), first_revision);

    let cancelled = session
        .answer_prompt(second_prompt.token, CloseDecision::Cancel)
        .expect("cancel accepted");
    assert!(matches!(cancelled, CloseProgress::Cancelled(_)));
    assert!(session.view().prompt.is_none());
    assert_eq!(session.view().tabs.len(), 2);
    assert_eq!(session.view().active_doc.expect("active").body, "two");
}

fn revision_of_tab(session: &NoteSession, open: nekooffice_docs::OpenId) -> u64 {
    session
        .view()
        .tabs
        .iter()
        .find(|tab| tab.open == open)
        .expect("tab")
        .revision
        .get()
}

#[test]
fn window_intermediate_discard_keeps_sources_until_done() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = dirty_note(&mut session, NoteKind::Md, "one");
    let second = dirty_note(&mut session, NoteKind::Mdx, "two");
    let prompt = match session.begin_close_window().expect("window close") {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(prompt.target, first);
    let next = match session
        .answer_prompt(prompt.token, CloseDecision::Discard)
        .expect("intermediate discard")
    {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected next prompt, got {other:?}"),
    };
    assert_eq!(next.target, second);
    let mid = session.view();
    assert_eq!(mid.tabs.len(), 2);
    assert!(mid.tabs.iter().find(|t| t.open == first).unwrap().dirty);
    match session
        .answer_prompt(next.token, CloseDecision::Discard)
        .expect("final discard")
    {
        CloseProgress::Done(closed) => assert_eq!(closed, vec![first, second]),
        other => panic!("expected done, got {other:?}"),
    }
    let done = session.view();
    assert!(done.tabs.is_empty());
    assert!(done.prompt.is_none());
    assert_eq!(done.active, nekooffice_docs::ActiveView::Page(Page::Home));
}

#[test]
fn prompt_modal_blocks_new_navigation_activation_and_other_close() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = dirty_note(&mut session, NoteKind::Md, "one");
    let second = session.new_note(NoteKind::Mdx).expect("second note");
    let prompt = match session.begin_close_tab(first).expect("single close") {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    };
    assert_eq!(session.new_note(NoteKind::Md), Err(NoteError::PromptActive));
    assert_eq!(
        session.show_page(Page::Templates),
        Err(NoteError::PromptActive)
    );
    assert_eq!(session.activate(first), Err(NoteError::PromptActive));
    assert_eq!(
        session.begin_close_tab(second),
        Err(NoteError::PromptActive)
    );
    assert_eq!(session.begin_close_window(), Err(NoteError::PromptActive));
    let live = session.view().prompt.expect("prompt kept");
    assert_eq!(live.token, prompt.token);
    assert_eq!(session.view().active_doc.expect("active").open, second);
    assert_eq!(session.view().tabs.len(), 2);
}

#[test]
fn overflow_seed_fails_closed_without_tabs() {
    let mut documents = NoteSession::new(NoteSeed {
        documents: u64::MAX,
        displays: 0,
    });
    assert_eq!(
        documents.new_note(NoteKind::Md),
        Err(NoteError::SequenceExhausted)
    );
    assert!(documents.view().tabs.is_empty());
    let mut displays = NoteSession::new(NoteSeed {
        documents: 0,
        displays: u64::MAX,
    });
    assert_eq!(
        displays.new_note(NoteKind::Mdx),
        Err(NoteError::SequenceExhausted)
    );
    assert!(displays.view().tabs.is_empty());
}
