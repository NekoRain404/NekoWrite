use nekooffice_app::note::{
    CompositionOutcome, EditOutcome, HistoryOutcome, NoteError, NoteSeed, NoteSession,
};

#[test]
fn composition_pending_never_changes_source_and_commit_applies_once() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_tex().expect("tex");
    let generation = session.mount_editor(open).expect("mount");
    let CompositionOutcome::Started(token) = session
        .tex_composition_started(open, generation)
        .expect("start")
    else {
        panic!("expected started composition");
    };
    assert_eq!(
        session.view().active_tex.expect("tex").text,
        "",
        "preedit start must not mutate TexSource"
    );
    assert_eq!(session.pending_token(open), Some(token));
    assert_eq!(
        session.new_tex(),
        Err(NoteError::InputPending(open)),
        "pending composition blocks creating another tab"
    );

    assert!(matches!(
        session.tex_edit(open, generation, Some(token), "文"),
        Ok(EditOutcome::Applied {
            committed_input: true,
            ..
        })
    ));
    assert_eq!(session.view().active_tex.expect("tex").text, "文");
    assert_eq!(session.pending_token(open), None);
}

#[test]
fn composition_pending_blocks_activation_of_any_other_tab() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_tex().expect("first");
    let second = session.new_tex().expect("second");
    session.activate(first).expect("activate first");
    let first_generation = session.mount_editor(first).expect("mount first");
    assert!(matches!(
        session.tex_composition_started(first, first_generation),
        Ok(CompositionOutcome::Started(_))
    ));
    assert_eq!(
        session.activate(second),
        Err(NoteError::InputPending(first))
    );
    assert_eq!(session.view().active_tex.expect("tex").open, first);
}

#[test]
fn composition_cancel_clears_pending_and_stale_tokens_are_rejected_atomically() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_tex().expect("tex");
    let generation = session.mount_editor(open).expect("mount");
    let CompositionOutcome::Started(token) = session
        .tex_composition_started(open, generation)
        .expect("start")
    else {
        panic!("expected started composition");
    };
    assert!(matches!(
        session.tex_composition_ended(open, generation, Some(token)),
        Ok(CompositionOutcome::Cancelled)
    ));
    assert_eq!(session.pending_token(open), None);
    assert_eq!(session.view().active_tex.expect("tex").text, "");

    assert_eq!(
        session.tex_edit(open, generation, Some(token), "x"),
        Err(NoteError::StaleInput(open))
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "");
    assert_eq!(
        session.tex_edit(open, generation + 1, None, "x"),
        Err(NoteError::StaleEditor)
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "");
}

#[test]
fn history_stale_generation_and_prompt_never_mutate_tex_source() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_tex().expect("tex");
    let generation = session.mount_editor(open).expect("mount");
    session
        .tex_edit(open, generation, None, "one")
        .expect("edit");
    assert_eq!(
        session.tex_undo(open, generation + 99),
        HistoryOutcome::StaleIgnored
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "one");

    let progress = session.begin_close_tab(open).expect("close starts");
    assert!(matches!(
        progress,
        nekooffice_docs::CloseProgress::Prompt(_)
    ));
    assert_eq!(
        session.tex_undo(open, generation),
        HistoryOutcome::PromptBlocked
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "one");
    let prompt = session.view().prompt.expect("prompt");
    session
        .answer_prompt(prompt.token, nekooffice_docs::CloseDecision::Cancel)
        .expect("cancel");
    assert_eq!(
        session.tex_undo(open, generation),
        HistoryOutcome::Applied {
            revision: session.view().active_tex.expect("tex").revision,
            can_undo: false,
            can_redo: true,
        }
    );
}

#[test]
fn input_pending_rejects_tex_history_without_state_change() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_tex().expect("tex");
    let generation = session.mount_editor(open).expect("mount");
    session
        .tex_edit(open, generation, None, "one")
        .expect("edit");
    assert!(matches!(
        session.tex_composition_started(open, generation),
        Ok(CompositionOutcome::Started(_))
    ));
    assert_eq!(
        session.tex_undo(open, generation),
        HistoryOutcome::InputPending
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "one");
    assert_eq!(
        session.tex_redo(open, generation),
        HistoryOutcome::InputPending
    );
    assert_eq!(session.view().active_tex.expect("tex").text, "one");
}
