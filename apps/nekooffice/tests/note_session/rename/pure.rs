use super::*;
use std::ffi::OsStr;

use nekooffice_app::note::{
    CompositionOutcome, MAX_NOTE_TITLE_BYTES, NoteKind, NoteSeed, NoteSession, NoteTitleError,
};

fn open_dirty(session: &mut NoteSession) -> nekooffice_docs::OpenId {
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "dirty")
        .expect("edit");
    open
}

#[test]
fn pure_rename_targets_background_tab_and_keeps_display_raw_and_state() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first");
    let generation = session.mount_editor(first).expect("mount");
    session
        .edit_from_editor(first, generation, None, "body")
        .expect("edit");
    let second = session.new_note(NoteKind::Mdx).expect("second");
    assert_eq!(session.active_raw_title().as_deref(), Some("Untitled MDX"));
    let before = session.view();
    let before_tab = before
        .tabs
        .iter()
        .find(|tab| tab.open == first)
        .unwrap()
        .clone();
    let second_display = before
        .tabs
        .iter()
        .find(|tab| tab.open == second)
        .unwrap()
        .display;
    let raw = "  A\\bad\u{0001}\u{202E}  ";
    let expected = escape_inventory_display(OsStr::new(raw));
    assert_eq!(session.rename(first, raw.to_owned()), Ok(()));
    let after = session.view();
    let after_tab = after
        .tabs
        .iter()
        .find(|tab| tab.open == first)
        .unwrap()
        .clone();
    assert_eq!(after_tab.title, expected);
    assert_eq!(after_tab.open, before_tab.open);
    assert_eq!(after_tab.display, before_tab.display);
    assert_eq!(after_tab.revision, before_tab.revision);
    assert_eq!(after_tab.dirty, before_tab.dirty);
    assert_eq!(session.capture_copy(first).expect("capture").bytes, b"body");
    assert_eq!(session.rename(second, "same".to_owned()), Ok(()));
    assert_eq!(session.rename(first, "same".to_owned()), Ok(()));
    let titles: Vec<_> = session
        .view()
        .tabs
        .iter()
        .map(|tab| (tab.open, tab.display, tab.title.clone()))
        .collect();
    assert_eq!(
        titles,
        vec![
            (first, before_tab.display, "same".to_owned()),
            (second, second_display, "same".to_owned()),
        ]
    );
}

#[test]
fn pure_rename_errors_follow_frozen_order_and_boundaries() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = open_dirty(&mut session);
    for (raw, expected) in [
        (String::new(), NoteTitleError::Empty),
        (" \t\n ".to_owned(), NoteTitleError::Empty),
        (
            "a".repeat(MAX_NOTE_TITLE_BYTES + 1),
            NoteTitleError::TooLong,
        ),
        ("汉".repeat(86), NoteTitleError::TooLong),
    ] {
        let title_before = session.view().tabs[0].title.clone();
        let raw_before = session.active_raw_title();
        assert_eq!(session.rename(open, raw), Err(expected));
        assert_eq!(session.view().tabs[0].title, title_before);
        assert_eq!(session.active_raw_title(), raw_before);
    }
    assert_eq!(
        session.rename(open, "a".repeat(MAX_NOTE_TITLE_BYTES)),
        Ok(())
    );
    assert_eq!(session.rename(open, "汉".repeat(85)), Ok(()));
    let closed = session.new_note(NoteKind::Md).expect("closed");
    let _ = session.begin_close_tab(closed).expect("clean close");
    assert_eq!(
        session.rename(closed, "gone".to_owned()),
        Err(NoteTitleError::NoSuchTab)
    );
    assert_eq!(session.view().tabs.len(), 1);
}

#[test]
fn pure_prompt_live_blocks_rename_and_later_prompt_uses_new_title() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = open_dirty(&mut session);
    let prompt = match session.begin_close_tab(open).expect("prompt") {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt,
        other => panic!("unexpected close progress: {other:?}"),
    };
    assert_eq!(
        session.rename(open, "Blocked".to_owned()),
        Err(NoteTitleError::PromptActive)
    );
    assert_eq!(session.view().tabs[0].title, "Untitled MD");
    assert_eq!(session.active_raw_title().as_deref(), Some("Untitled MD"));
    assert_eq!(
        session.view().prompt.as_ref().map(|p| p.title.as_str()),
        Some("Untitled MD")
    );
    let _ = session
        .answer_prompt(prompt.token, nekooffice_docs::CloseDecision::Cancel)
        .expect("cancel");
    assert_eq!(session.rename(open, "New title".to_owned()), Ok(()));
    let prompt = match session.begin_close_tab(open).expect("prompt again") {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt,
        other => panic!("unexpected close progress: {other:?}"),
    };
    assert_eq!(prompt.title, "New title");
    assert_eq!(session.view().tabs[0].title, "New title");
}

#[test]
fn pure_target_ime_pending_rejects_only_the_pending_target() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first");
    let second = session.new_note(NoteKind::Mdx).expect("second");
    session.activate(first).expect("activate first");
    let generation = session.mount_editor(first).expect("mount");
    assert!(matches!(
        session.composition_started(first, generation),
        Ok(CompositionOutcome::Started(_))
    ));
    assert_eq!(
        session.rename(first, "blocked".to_owned()),
        Err(NoteTitleError::InputPending)
    );
    assert_eq!(
        session.rename(first, String::new()),
        Err(NoteTitleError::Empty)
    );
    assert_eq!(
        session.rename(first, "a".repeat(MAX_NOTE_TITLE_BYTES + 1)),
        Err(NoteTitleError::TooLong)
    );
    assert_eq!(session.rename(second, "renamed".to_owned()), Ok(()));
    assert_eq!(session.view().tabs[1].title, "renamed");
}

#[test]
fn pure_open_source_compatibility_and_with_raw_prefill() {
    let mut session = NoteSession::new(NoteSeed::default());
    let legacy = session
        .open_source(NoteKind::Mdx, "A\\u{202E}.mdx", "body")
        .expect("legacy");
    assert_eq!(session.view().tabs[0].title, "A\\u{202E}.mdx");
    assert_eq!(
        session.active_raw_title().as_deref(),
        Some("A\\u{202E}.mdx")
    );
    let raw = "bad\u{0001}\\name.md";
    let display = escape_inventory_display(OsStr::new(raw));
    let opened = session
        .open_source_with_raw(NoteKind::Md, display.clone(), raw.to_owned(), "source")
        .expect("with raw");
    assert_eq!(session.view().active_doc.as_ref().unwrap().title, display);
    assert_eq!(session.active_raw_title().as_deref(), Some(raw));
    assert!(session.view().active_doc.as_ref().unwrap().opened_copy);
    let before = session.view().active_doc.unwrap();
    assert_eq!(session.rename(opened, raw.to_owned()), Ok(()));
    let after = session.view().active_doc.unwrap();
    assert_eq!(after.title, display);
    assert_eq!(after.body, before.body);
    assert_eq!(after.assembled, before.assembled);
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.dirty, before.dirty);
    assert_eq!(after.opened_copy, before.opened_copy);
    assert_eq!(session.rename(legacy, raw.to_owned()), Ok(()));
    assert_eq!(session.view().tabs[0].title, display);
}
