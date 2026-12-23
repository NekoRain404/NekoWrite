use nekooffice_app::note::{EditOutcome, HistoryOutcome, NoteKind, NoteSeed, NoteSession};

fn edit(session: &mut NoteSession, open: nekooffice_docs::OpenId, generation: u64, text: &str) {
    session
        .edit_from_editor(open, generation, None, text)
        .expect("accepted edit");
}

#[test]
fn edits_undo_redo_revision_dirty_and_redo_clear_follow_body_history() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    assert_eq!(session.undo(open, generation), HistoryOutcome::NoOp);
    assert_eq!(session.redo(open, generation), HistoryOutcome::NoOp);
    assert!(!session.view().active_doc.unwrap().can_undo);

    edit(&mut session, open, generation, "a");
    edit(&mut session, open, generation, "ab");
    let view = session.view();
    let doc = view.active_doc.unwrap();
    assert_eq!(doc.body, "ab");
    assert_eq!(doc.assembled, "ab");
    assert!(doc.can_undo && !doc.can_redo);
    assert_eq!(doc.revision.get(), 2);
    assert!(doc.dirty);

    match session.undo(open, generation) {
        HistoryOutcome::Applied {
            revision,
            can_undo,
            can_redo,
        } => {
            assert_eq!(revision.get(), 3);
            assert!(can_undo && can_redo);
        }
        other => panic!("unexpected undo outcome: {other:?}"),
    }
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "a");
    assert_eq!(doc.assembled, "a");
    assert_eq!(doc.revision.get(), 3);
    assert!(doc.dirty);

    match session.undo(open, generation) {
        HistoryOutcome::Applied {
            revision,
            can_undo,
            can_redo,
        } => {
            assert_eq!(revision.get(), 4);
            assert!(!can_undo && can_redo);
        }
        other => panic!("unexpected undo outcome: {other:?}"),
    }
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "");
    assert_eq!(doc.assembled, "");
    assert_eq!(doc.revision.get(), 4);
    assert!(doc.dirty, "restoring initial text must stay dirty");
    assert!(!doc.can_undo && doc.can_redo);
    assert_eq!(session.undo(open, generation), HistoryOutcome::NoOp);
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 4);

    session.redo(open, generation);
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "a");
    assert_eq!(doc.revision.get(), 5);
    assert!(doc.can_undo && doc.can_redo);
    session.redo(open, generation);
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "ab");
    assert_eq!(doc.revision.get(), 6);
    assert!(!doc.can_redo);
    assert_eq!(session.redo(open, generation), HistoryOutcome::NoOp);

    session.undo(open, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "a");
    edit(&mut session, open, generation, "ac");
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "ac");
    assert_eq!(doc.revision.get(), 8);
    assert!(!doc.can_redo, "new edit after undo clears redo");
    assert_eq!(session.redo(open, generation), HistoryOutcome::NoOp);
    assert_eq!(session.view().active_doc.unwrap().body, "ac");
}

#[test]
fn same_value_and_ime_commit_record_exactly_the_accepted_changes() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    edit(&mut session, open, generation, "same");
    assert_eq!(
        session.edit_from_editor(open, generation, None, "same"),
        Ok(EditOutcome::Unchanged)
    );
    assert_eq!(session.view().active_doc.unwrap().revision.get(), 1);
    session.undo(open, generation);
    assert_eq!(session.view().active_doc.unwrap().body, "");
    assert_eq!(session.undo(open, generation), HistoryOutcome::NoOp);

    let mut ime = NoteSession::new(NoteSeed::default());
    let open = ime.new_note(NoteKind::Md).expect("md");
    let generation = ime.mount_editor(open).expect("mount");
    let token = match ime.composition_started(open, generation) {
        Ok(nekooffice_app::note::CompositionOutcome::Started(token)) => token,
        other => panic!("unexpected composition start: {other:?}"),
    };
    assert!(!ime.view().active_doc.unwrap().can_undo);
    match ime
        .edit_from_editor(open, generation, Some(token), "ni")
        .expect("commit")
    {
        EditOutcome::Applied {
            revision,
            committed_input: true,
        } => assert_eq!(revision.get(), 1),
        other => panic!("unexpected commit outcome: {other:?}"),
    }
    let doc = ime.view().active_doc.unwrap();
    assert_eq!(doc.body, "ni");
    assert!(doc.can_undo);
    ime.undo(open, generation);
    assert_eq!(ime.view().active_doc.unwrap().body, "");
    assert_eq!(ime.view().active_doc.unwrap().revision.get(), 2);
    ime.redo(open, generation);
    assert_eq!(ime.view().active_doc.unwrap().body, "ni");
    assert_eq!(ime.view().active_doc.unwrap().revision.get(), 3);

    let mut cancel = NoteSession::new(NoteSeed::default());
    let open = cancel.new_note(NoteKind::Md).expect("md");
    let generation = cancel.mount_editor(open).expect("mount");
    let token = match cancel.composition_started(open, generation) {
        Ok(nekooffice_app::note::CompositionOutcome::Started(token)) => token,
        other => panic!("unexpected composition start: {other:?}"),
    };
    let ended = cancel.composition_ended(open, generation, Some(token));
    assert!(matches!(
        ended,
        Ok(nekooffice_app::note::CompositionOutcome::Cancelled)
    ));
    assert!(!cancel.view().active_doc.unwrap().can_undo);
    assert_eq!(cancel.undo(open, generation), HistoryOutcome::NoOp);
    assert_eq!(cancel.view().active_doc.unwrap().revision.get(), 0);
}

#[test]
fn refused_edit_and_stale_pending_edit_do_not_record_history() {
    let mut refused = NoteSession::new(NoteSeed::default()).with_edit_refusal_once();
    let open = refused.new_note(NoteKind::Md).expect("md");
    let generation = refused.mount_editor(open).expect("mount");
    assert!(
        refused
            .edit_from_editor(open, generation, None, "x")
            .is_err()
    );
    assert_eq!(refused.view().active_doc.unwrap().revision.get(), 0);
    assert!(!refused.view().active_doc.unwrap().can_undo);
    edit(&mut refused, open, generation, "x");
    refused.undo(open, generation);
    assert_eq!(refused.view().active_doc.unwrap().body, "");
    assert_eq!(refused.undo(open, generation), HistoryOutcome::NoOp);

    let mut stale = NoteSession::new(NoteSeed::default());
    let open = stale.new_note(NoteKind::Md).expect("md");
    let generation = stale.mount_editor(open).expect("mount");
    let token = match stale.composition_started(open, generation) {
        Ok(nekooffice_app::note::CompositionOutcome::Started(token)) => token,
        other => panic!("unexpected composition start: {other:?}"),
    };
    assert!(stale.edit_from_editor(open, generation, None, "x").is_err());
    assert!(!stale.view().active_doc.unwrap().can_undo);
    let _ = stale.composition_ended(open, generation, Some(token));
    assert_eq!(stale.view().active_doc.unwrap().body, "");
    assert_eq!(stale.undo(open, generation), HistoryOutcome::NoOp);
}

#[test]
fn opened_copy_undo_redoes_body_around_fixed_envelope_and_rename_keeps_history() {
    let mut session = NoteSession::new(NoteSeed::default());
    let raw = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
    let open = session
        .open_source(NoteKind::Mdx, "copy.mdx", raw)
        .expect("open copy");
    let generation = session.mount_editor(open).expect("mount");
    let initial_body = session.view().active_doc.unwrap().body;
    assert_eq!(session.view().active_doc.unwrap().assembled, raw);
    edit(&mut session, open, generation, "changed");
    assert_ne!(session.view().active_doc.unwrap().assembled, raw);
    assert_eq!(session.view().active_doc.unwrap().body, "changed");
    session
        .rename(open, "New title".to_owned())
        .expect("rename");
    assert_eq!(session.view().active_doc.unwrap().title, "New title");
    session.undo(open, generation);
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, initial_body);
    assert_eq!(doc.assembled, raw);
    assert_eq!(doc.title, "New title");
    assert!(doc.dirty);
    assert_eq!(doc.revision.get(), 2);
    session.redo(open, generation);
    let doc = session.view().active_doc.unwrap();
    assert_eq!(doc.body, "changed");
    assert_ne!(doc.assembled, raw);
    assert_eq!(doc.title, "New title");
    assert_eq!(doc.revision.get(), 3);
}
