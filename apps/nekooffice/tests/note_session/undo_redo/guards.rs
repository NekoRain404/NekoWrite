use nekooffice_app::note::{CompositionOutcome, HistoryOutcome, NoteKind, NoteSeed, NoteSession};
use nekooffice_docs::CloseDecision;

fn edit(session: &mut NoteSession, open: nekooffice_docs::OpenId, generation: u64, text: &str) {
    session
        .edit_from_editor(open, generation, None, text)
        .expect("accepted edit");
}

#[test]
fn stale_generation_inactive_target_and_cross_tab_calls_do_not_change_state() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first");
    let first_gen = session.mount_editor(first).expect("mount first");
    edit(&mut session, first, first_gen, "one");
    let second = session.new_note(NoteKind::Mdx).expect("second");
    let second_gen = session.mount_editor(second).expect("mount second");
    edit(&mut session, second, second_gen, "two");

    assert_eq!(session.undo(first, first_gen), HistoryOutcome::StaleIgnored);
    assert_eq!(session.redo(first, first_gen), HistoryOutcome::StaleIgnored);
    assert_eq!(
        session.undo(second, second_gen + 100),
        HistoryOutcome::StaleIgnored
    );
    assert_eq!(session.undo(second, 0), HistoryOutcome::StaleIgnored);
    assert_eq!(session.view().active_doc.unwrap().body, "two");
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 1);

    session.undo(second, second_gen);
    assert_eq!(session.view().active_doc.unwrap().body, "");
    session.activate(first).expect("activate first");
    assert_eq!(session.view().active_doc.unwrap().body, "one");
    session.undo(first, first_gen);
    assert_eq!(session.view().active_doc.unwrap().body, "");
    session.activate(second).expect("activate second");
    session.redo(second, second_gen);
    assert_eq!(session.view().active_doc.unwrap().body, "two");
    session.activate(first).expect("activate first");
    session.redo(first, first_gen);
    assert_eq!(session.view().active_doc.unwrap().body, "one");

    let fresh_gen = session.mount_editor(first).expect("remount first");
    assert_ne!(fresh_gen, first_gen);
    assert_eq!(session.undo(first, first_gen), HistoryOutcome::StaleIgnored);
    assert_eq!(session.view().active_doc.unwrap().body, "one");
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 3);
}

#[test]
fn any_live_prompt_blocks_undo_and_redo_without_changing_body_or_history() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    edit(&mut session, open, generation, "dirty");
    let prompt = match session.begin_close_tab(open).expect("prompt") {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt,
        other => panic!("unexpected prompt: {other:?}"),
    };
    assert_eq!(
        session.undo(open, generation),
        HistoryOutcome::PromptBlocked
    );
    assert_eq!(
        session.redo(open, generation),
        HistoryOutcome::PromptBlocked
    );
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "dirty");
    assert_eq!(doc.revision.get(), 1);
    assert!(doc.can_undo);
    session
        .answer_prompt(prompt.token, CloseDecision::Cancel)
        .expect("cancel prompt");
    session.undo(open, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "");
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 2);

    let window_prompt = match session.begin_close_window().expect("window prompt") {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt,
        other => panic!("unexpected window prompt: {other:?}"),
    };
    assert_eq!(
        session.redo(open, generation),
        HistoryOutcome::PromptBlocked
    );
    assert_eq!(session.view().active_doc.unwrap().body, "");
    session
        .answer_prompt(window_prompt.token, CloseDecision::Cancel)
        .expect("cancel window prompt");
    session.redo(open, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "dirty");
}

#[test]
fn target_ime_pending_blocks_history_until_composition_is_cancelled() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    edit(&mut session, open, generation, "base");
    let token = match session.composition_started(open, generation) {
        Ok(CompositionOutcome::Started(token)) => token,
        other => panic!("unexpected composition start: {other:?}"),
    };
    assert_eq!(session.undo(open, generation), HistoryOutcome::InputPending);
    assert_eq!(session.redo(open, generation), HistoryOutcome::InputPending);
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "base");
    assert_eq!(doc.revision.get(), 1);
    assert!(doc.input_pending);
    assert!(doc.can_undo);
    assert!(matches!(
        session.composition_ended(open, generation, Some(token)),
        Ok(CompositionOutcome::Cancelled)
    ));
    session.undo(open, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "");
}

#[test]
fn new_and_opened_tabs_start_with_empty_history() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first");
    let generation = session.mount_editor(first).expect("mount");
    edit(&mut session, first, generation, "history");
    let second = session.new_note(NoteKind::Mdx).expect("second");
    let second_gen = session.mount_editor(second).expect("mount second");
    assert!(!session.view().active_doc.unwrap().can_undo);
    assert!(!session.view().active_doc.unwrap().can_redo);
    assert_eq!(session.undo(second, second_gen), HistoryOutcome::NoOp);
    let opened = session
        .open_source_with_raw(
            NoteKind::Md,
            "copy.md".to_owned(),
            "copy.md".to_owned(),
            "body",
        )
        .expect("open copy");
    let opened_gen = session.mount_editor(opened).expect("mount copy");
    assert!(!session.view().active_doc.unwrap().can_undo);
    assert_eq!(session.undo(opened, opened_gen), HistoryOutcome::NoOp);
    session.activate(first).expect("activate first");
    session.undo(first, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "");
}

#[test]
fn closed_tab_cannot_be_undone_and_active_document_without_tab_is_no_such_tab() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    edit(&mut session, open, generation, "closing");
    let prompt = match session.begin_close_tab(open).expect("prompt") {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt,
        other => panic!("unexpected prompt: {other:?}"),
    };
    let done = session
        .answer_prompt(prompt.token, CloseDecision::Discard)
        .expect("discard");
    assert!(matches!(done, nekooffice_docs::CloseProgress::Done(_)));
    assert!(session.view().active_doc.is_none());
    assert_eq!(session.undo(open, generation), HistoryOutcome::StaleIgnored);
}
