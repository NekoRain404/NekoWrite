use nekooffice_app::note::{NoteError, NoteKind, NoteSeed, NoteSession};
use nekooffice_docs::{ActiveView, OpenId, Page};

fn three_tabs() -> (NoteSession, OpenId, OpenId, OpenId) {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.new_note(NoteKind::Md).expect("first");
    let generation = session.mount_editor(first).expect("mount");
    session
        .edit_from_editor(first, generation, None, "edited")
        .expect("edit");
    let second = session
        .open_source_with_raw(
            NoteKind::Mdx,
            "two.mdx".to_owned(),
            "two.mdx".to_owned(),
            "copy body",
        )
        .expect("copy");
    let third = session.new_note(NoteKind::Md).expect("third");
    (session, first, second, third)
}

#[test]
fn empty_tabs_noop_on_every_page() {
    let mut session = NoteSession::new(NoteSeed::default());
    assert_eq!(session.cycle_tabs(1), Ok(None));
    assert_eq!(session.cycle_tabs(-1), Ok(None));
    assert_eq!(session.active(), ActiveView::Page(Page::Home));
    session.show_page(Page::Templates).expect("templates");
    assert_eq!(session.cycle_tabs(1), Ok(None));
    assert_eq!(session.cycle_tabs(-1), Ok(None));
    assert_eq!(session.active(), ActiveView::Page(Page::Templates));
}

#[test]
fn three_tabs_wrap_forward_and_backward() {
    let (mut session, first, second, third) = three_tabs();
    assert_eq!(session.active(), ActiveView::Document(third));
    assert_eq!(session.cycle_tabs(1), Ok(Some(first)));
    assert_eq!(session.active(), ActiveView::Document(first));
    assert_eq!(session.cycle_tabs(1), Ok(Some(second)));
    assert_eq!(session.cycle_tabs(-1), Ok(Some(first)));
    assert_eq!(session.cycle_tabs(-1), Ok(Some(third)));
    assert_eq!(session.cycle_tabs(1), Ok(Some(first)));
}

#[test]
fn home_and_templates_cycle_to_first_forward_and_last_backward() {
    let (mut session, first, _, last) = three_tabs();
    session.show_page(Page::Home).expect("home");
    assert_eq!(session.cycle_tabs(1), Ok(Some(first)));
    assert_eq!(session.active(), ActiveView::Document(first));
    session.show_page(Page::Home).expect("home");
    assert_eq!(session.cycle_tabs(-1), Ok(Some(last)));
    session.show_page(Page::Templates).expect("templates");
    assert_eq!(session.cycle_tabs(1), Ok(Some(first)));
    session.show_page(Page::Templates).expect("templates");
    assert_eq!(session.cycle_tabs(-1), Ok(Some(last)));
}

#[test]
fn single_tab_cycle_returns_same_active_without_mutation() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("note");
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "body")
        .expect("edit");
    let before = session.view();
    assert_eq!(session.cycle_tabs(1), Ok(Some(open)));
    assert_eq!(session.cycle_tabs(-1), Ok(Some(open)));
    assert_eq!(session.active(), ActiveView::Document(open));
    assert_eq!(session.view(), before);
}

#[test]
fn dirty_opened_copy_and_revision_survive_cycling() {
    let (mut session, first, second, _) = three_tabs();
    let before = session.view();
    assert!(before.tabs[0].dirty);
    assert_eq!(before.tabs[0].revision.get(), 1);
    session.cycle_tabs(1).expect("cycle");
    session.cycle_tabs(1).expect("cycle");
    let at_second = session.view();
    assert_eq!(at_second.tabs, before.tabs);
    let doc = at_second.active_doc.expect("second active");
    assert_eq!(doc.open, second);
    assert!(doc.opened_copy);
    assert_eq!(doc.assembled, "copy body");
    session.cycle_tabs(1).expect("cycle");
    session.cycle_tabs(-1).expect("cycle");
    assert_eq!(session.active(), ActiveView::Document(second));
    session.cycle_tabs(1).expect("cycle");
    let third_doc = session.view().active_doc.expect("third");
    assert!(!third_doc.opened_copy);
    session.cycle_tabs(1).expect("cycle");
    let first_doc = session.view().active_doc.expect("first");
    assert_eq!(first_doc.open, first);
    assert!(first_doc.dirty);
    assert_eq!(first_doc.revision.get(), 1);
    assert_eq!(first_doc.assembled, "edited");
}

#[test]
fn prompt_active_and_ime_input_pending_are_rejected_without_change() {
    let (mut session, first, _, _) = three_tabs();
    session.activate(first).expect("activate first");
    let prompt = session.begin_close_tab(first).expect("prompt");
    let token = match prompt {
        nekooffice_docs::CloseProgress::Prompt(prompt) => prompt.token,
        other => panic!("unexpected prompt progress: {other:?}"),
    };
    let before = session.view();
    assert_eq!(session.cycle_tabs(1), Err(NoteError::PromptActive));
    assert_eq!(session.view(), before);
    assert_eq!(session.active(), ActiveView::Document(first));
    let _ = session
        .answer_prompt(token, nekooffice_docs::CloseDecision::Cancel)
        .expect("cancel prompt");

    let generation = session.mount_editor(first).expect("mount");
    let pending = session
        .composition_started(first, generation)
        .expect("compose");
    assert!(matches!(
        pending,
        nekooffice_app::note::CompositionOutcome::Started(_)
    ));
    let before = session.view();
    assert_eq!(session.cycle_tabs(1), Err(NoteError::InputPending(first)));
    assert_eq!(session.view(), before);
    assert_eq!(session.active(), ActiveView::Document(first));
    let token = session.pending_token(first).expect("pending token");
    let _ = session
        .composition_ended(first, generation, Some(token))
        .expect("cancel compose");
    assert!(session.cycle_tabs(1).expect("cycle").is_some());
}
