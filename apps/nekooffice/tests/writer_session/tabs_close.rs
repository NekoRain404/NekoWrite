use std::sync::Arc;

use nekooffice_docs::{ActiveView, CloseDecision, CloseProgress, Page, WriterFormat};
use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterPreview};

use crate::note::note_commands::{NoteCommandId, dispatch_keyboard_command};
use crate::note::writer_open::OpenedWriter;
use crate::note::{NoteKind, NoteSeed, NoteSession, SavePhase, TabKind};

use super::support::*;

fn opened(text: &str) -> OpenedWriter {
    OpenedWriter {
        title: "a.docx".to_owned(),
        leaf: "a.docx".to_owned(),
        format: DocFileFormat::Docx,
        preview: WriterPreview {
            text: text.to_owned(),
            truncated: false,
        },
        original: Arc::from(b"original".as_slice()),
    }
}

#[test]
fn mixed_note_tex_writer_tabs_isolate_content_and_writer_close_is_clean() {
    let mut session = NoteSession::new(NoteSeed::default());
    let note = session.new_note(NoteKind::Md).expect("note");
    let generation = session.mount_editor(note).expect("mount");
    session
        .edit_from_editor(note, generation, None, "note body")
        .expect("edit note");
    let tex = session.new_tex().expect("tex");
    let tex_generation = session.mount_editor(tex).expect("mount");
    session
        .tex_edit(tex, tex_generation, None, "\\section{One}")
        .expect("edit tex");
    let writer = session
        .open_writer_preview(opened("writer preview"))
        .expect("writer");

    let view = session.view();
    assert_eq!(view.tabs.len(), 3);
    assert_eq!(
        view.tabs.iter().map(|tab| tab.kind).collect::<Vec<_>>(),
        vec![TabKind::Note, TabKind::Tex, TabKind::Writer]
    );
    assert_eq!(view.active, ActiveView::Document(writer));
    assert!(view.active_writer.is_some());
    assert!(view.active_doc.is_none());
    assert!(view.active_tex.is_none());
    assert_eq!(
        view.active_writer.expect("writer").preview,
        "writer preview"
    );

    assert_eq!(
        session.capture_active_save().unwrap_err(),
        crate::note::NoteError::NoActiveDocument
    );
    assert_eq!(
        session.capture_active_copy().unwrap_err(),
        crate::note::NoteError::NoActiveDocument
    );
    assert_eq!(session.pending_token(writer), None);
    assert_eq!(session.mount_editor(writer), None);
    assert_eq!(
        session
            .edit_from_editor(writer, 1, None, "nope")
            .unwrap_err(),
        crate::note::NoteError::StaleEditor
    );
    assert_eq!(
        session.composition_started(writer, 1).unwrap_err(),
        crate::note::NoteError::StaleEditor
    );
    assert!(session.writer_tabs.contains_key(&writer));
    assert!(session.tabs.contains_key(&note));
    assert!(session.tex_tabs.contains_key(&tex));

    let progress = session.begin_close_tab(note).expect("close note");
    let CloseProgress::Prompt(prompt) = progress else {
        panic!("expected dirty note prompt");
    };
    assert!(session.writer_tabs.contains_key(&writer));
    let _ = session.answer_prompt(prompt.token, CloseDecision::Cancel);

    session.activate(tex).expect("activate tex");
    assert!(session.view().active_tex.is_some());
    assert!(session.view().active_writer.is_none());
    session.activate(writer).expect("activate writer");
    assert!(session.view().active_writer.is_some());

    let done = session.begin_close_tab(writer).expect("close writer");
    assert!(matches!(done, CloseProgress::Done(_)));
    assert!(!session.writer_tabs.contains_key(&writer));
    assert!(session.workspace.snapshot(writer).is_none());
    assert_eq!(session.view().tabs.len(), 2);
    assert!(session.tabs.contains_key(&note));
    assert!(session.tex_tabs.contains_key(&tex));

    let mut progress = session.begin_close_window().expect("close window");
    while let CloseProgress::Prompt(prompt) = progress {
        progress = session
            .answer_prompt(prompt.token, CloseDecision::Discard)
            .expect("discard round");
    }
    assert!(matches!(progress, CloseProgress::Done(_)));
    assert!(session.writer_tabs.is_empty());
    assert!(session.tabs.is_empty());
    assert!(session.tex_tabs.is_empty());
    assert_eq!(session.workspace.active(), ActiveView::Page(Page::Home));
}

#[test]
fn clean_mixed_window_close_has_no_writer_prompt_and_cleans_writer_state() {
    let mut session = NoteSession::new(NoteSeed::default());
    let _note = session.new_note(NoteKind::Md).expect("note");
    let _tex = session.new_tex().expect("tex");
    let writer = session
        .open_writer_preview(opened("clean"))
        .expect("writer");
    assert!(session.writer_tabs.contains_key(&writer));
    let progress = session.begin_close_window().expect("close window");
    assert!(matches!(progress, CloseProgress::Done(_)));
    assert!(session.writer_tabs.is_empty());
    assert!(session.tabs.is_empty());
    assert!(session.tex_tabs.is_empty());
    assert!(session.workspace.tabs().is_empty());
    assert_eq!(session.workspace.active(), ActiveView::Page(Page::Home));
}

#[test]
fn closing_one_writer_tab_frees_state_and_keeps_other_writer_tab_intact() {
    let mut session = NoteSession::new(NoteSeed::default());
    let first = session.open_writer_preview(opened("first")).expect("first");
    let second = session
        .open_writer_preview(opened("second"))
        .expect("second");
    assert_eq!(session.writer_tabs.len(), 2);
    assert_eq!(session.writer_tabs[&second].display, 2);
    session.activate(first).expect("activate first");
    let progress = session.begin_close_tab(second).expect("close background");
    assert!(matches!(progress, CloseProgress::Done(_)));
    assert!(!session.writer_tabs.contains_key(&second));
    assert!(session.writer_tabs.contains_key(&first));
    assert_eq!(session.writer_tabs[&first].preview, "first");
    assert_eq!(
        session.view().active_writer.expect("active").preview,
        "first"
    );
    let progress = session.begin_close_tab(first).expect("close active");
    assert!(matches!(progress, CloseProgress::Done(_)));
    assert!(session.writer_tabs.is_empty());
    assert_eq!(session.view().active, ActiveView::Page(Page::Home));
    let reopened = session
        .open_writer_preview(opened("again"))
        .expect("reopen");
    assert_ne!(reopened, first);
    assert_ne!(reopened, second);
    assert_eq!(session.writer_tabs[&reopened].display, 3);
}

#[test]
fn writer_active_blocks_note_palette_new_search_save_but_allows_close_cycle() -> Result<(), String>
{
    run_in_engine(|| {
        let note = make_note(default_ports(), 0);
        let writer = note
            .session
            .with(|session| session.open_writer_preview(opened("writer")))
            .expect("writer");
        note.sync();
        let initial_tabs = note.session.with(|session| session.view().tabs.len());
        for command in [NoteCommandId::NewMd, NoteCommandId::SearchTabs] {
            dispatch_keyboard_command(&note, command);
        }
        assert_eq!(
            note.session.with(|session| session.view().tabs.len()),
            initial_tabs
        );
        assert!(!note.search_open.get_untracked());
        dispatch_keyboard_command(&note, NoteCommandId::Save);
        assert_eq!(note.save_phase.get_untracked(), SavePhase::Idle);
        assert!(note.save_ticket.get_untracked().is_none());
        assert!(!note.save_pending_untracked());
        assert!(!note.tex_copy_pending_untracked());
        assert!(!note.writer_copy_pending_untracked());

        let note_tab = note
            .session
            .with(|session| session.new_note(NoteKind::Md))
            .expect("note tab");
        note.sync();
        assert_eq!(
            note.session.with(|session| session.active()),
            ActiveView::Document(note_tab)
        );
        note.session
            .with(|session| session.activate(writer))
            .expect("writer active");
        note.sync();
        note.cycle_tabs(1);
        assert_ne!(
            note.session.with(|session| session.active()),
            ActiveView::Document(writer)
        );
        note.session
            .with(|session| session.activate(writer))
            .expect("writer active");
        note.sync();
        dispatch_keyboard_command(&note, NoteCommandId::CloseTab);
        assert!(
            !note
                .session
                .with(|session| session.writer_tabs.contains_key(&writer))
        );
        assert!(
            !note
                .view
                .get_untracked()
                .tabs
                .iter()
                .any(|tab| tab.open == writer)
        );
        Ok(())
    })
}

#[test]
fn writer_ui_tab_close_has_no_prompt_and_returns_home() -> Result<(), String> {
    let mut app = start_writer_app(ports_with_codec(Arc::new(WordcraftCodec)), |note| note)?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("clean.docx", &docx_with_text("body"))])?;
    app.wait_for("id:writer-preview-panel")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 clean.docx");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-home-open-writer")?;
    assert!(!present(&app, "id:writer-preview-panel")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn writer_tab_view_uses_doc_format_and_no_note_state() {
    let mut session = NoteSession::new(NoteSeed::default());
    let writer = session.open_writer_preview(opened("body")).expect("writer");
    let snapshot = session.workspace.snapshot(writer).expect("snapshot");
    assert_eq!(snapshot.format, WriterFormat::Doc);
    let view = session.view();
    let tab = view
        .tabs
        .iter()
        .find(|tab| tab.open == writer)
        .expect("tab");
    assert_eq!(tab.kind, TabKind::Writer);
    assert!(!tab.dirty);
    assert!(!tab.input_pending);
    assert_eq!(tab.revision.get(), 0);
    assert!(session.tabs.is_empty());
    assert!(session.tex_tabs.is_empty());
}
