use super::support::*;
use super::*;

#[test]
fn mixed_note_and_tex_tabs_isolate_content_and_tex_close_has_no_save_controls() -> Result<(), String>
{
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "tex-only")?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    paste_existing_note(&mut app, "note-only")?;

    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 Untitled MD •");
    assert_eq!(existing_note_editor(&app), "note-only");

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "tex-only");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "Close #1 Untitled LaTeX? Unsaved changes will be lost when this tab closes."
    );
    assert!(!present(&app, "id:note-close-save")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    assert!(!present(&app, "id:note-close-save-reason")?);
    assert!(present(&app, "id:note-close-cancel")?);
    assert!(present(&app, "id:note-close-discard")?);

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor(&app), "tex-only");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(existing_note_editor(&app), "note-only");
    Ok(())
}

#[test]
fn clean_tex_closes_without_prompt() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

fn paste_existing_note(app: &mut Headless, value: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(value))
}

fn existing_note_editor(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("note editor")
        .unwrap_or("")
        .to_owned()
}

#[test]
fn window_close_mixed_tex_and_note_prompts_each_target_and_cleans_discarded_tex()
-> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "tex-window")?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    paste_existing_note(&mut app, "note-window")?;

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled LaTeX?"
    );
    assert!(!present(&app, "id:note-close-save")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "Close window with unsaved changes in #2 Untitled MD?",
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 Untitled MD •");

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while app.window_ids()?.contains(&"main".to_owned()) {
        if std::time::Instant::now() >= deadline {
            return Err("main window did not close".to_owned());
        }
        app.next_change(Duration::from_millis(20))?;
    }
    assert!(app.quit());
    Ok(())
}

#[test]
fn note_session_actions_cannot_see_or_mutate_a_tex_tab() {
    use nekooffice_app::note::{HistoryOutcome, NoteError, NoteSeed, NoteSession, NoteTitleError};

    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_tex().expect("tex");
    let generation = session.mount_editor(open).expect("mount");
    session
        .tex_edit(open, generation, None, "\\unknown")
        .expect("edit");
    assert!(matches!(
        session.capture_active_save(),
        Err(NoteError::NoActiveDocument)
    ));
    assert!(matches!(
        session.capture_active_copy(),
        Err(NoteError::NoActiveDocument)
    ));
    assert!(matches!(
        session.capture_copy(open),
        Err(NoteError::NoActiveDocument)
    ));
    assert_eq!(
        session.rename(open, "renamed".to_owned()),
        Err(NoteTitleError::NoSuchTab)
    );
    assert!(session.search_tabs().is_empty());
    assert_eq!(session.undo(open, generation), HistoryOutcome::NoSuchTab);
    assert_eq!(session.redo(open, generation), HistoryOutcome::NoSuchTab);
    assert_eq!(session.view().active_tex.expect("tex").text, "\\unknown");
    assert_eq!(
        session.view().tabs[0].title,
        "Untitled LaTeX",
        "Note rename cannot alter canonical TeX title"
    );
}

#[test]
fn mixed_tabs_keep_model_undo_stacks_isolated() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "tex-undo-text")?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    paste_existing_note(&mut app, "note-undo-text")?;

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    app.press_key("mod+z")?;
    assert_eq!(editor(&app), "");
    app.press("id:note-tab-2")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(existing_note_editor(&app), "note-undo-text");
    app.press("id:note-undo")?;
    assert_eq!(existing_note_editor(&app), "");
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "");
    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), "tex-undo-text");
    Ok(())
}
