use super::*;
use nsh_core::PasteEvent;

const DIRTY: &str = "Unsaved changes — memory only, not saved";
const CANCELLED: &str = "Close cancelled — changes kept in memory.";

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn wait_prompt_gone(app: &mut Headless) -> Result<(), String> {
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))
}

#[test]
fn document_prompt_escape_cancels_and_preserves_body_revision_history_and_selection()
-> Result<(), String> {
    let (mut app, fake) = start_localized_save("en", Vec::new())?;
    new_note(&mut app, false)?;
    app.type_text("id:note-editor", "one")?;
    app.type_text("id:note-editor", "two")?;
    let revision = view_text(&app, "id:note-revision");
    let tab = view_text(&app, "id:note-tab-1");
    let source = memory_source(&app);
    app.press_key("mod+a")?;
    app.press_key("mod+w")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(editor_text(&app), "onetwo");

    app.press_key("escape")?;
    wait_prompt_gone(&mut app)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), tab);
    assert_eq!(editor_text(&app), "onetwo");
    assert_eq!(memory_source(&app), source);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-undo")?);
    assert!(!app.screen().enabled("id:note-redo")?);
    assert_eq!(fake.call_count(), 0, "Escape must not save");

    // No prompt remains, so a second Escape has no visible action.
    app.press_key("escape")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert_eq!(editor_text(&app), "onetwo");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(fake.call_count(), 0);

    // The existing select-all range survived: refocusing the same input and
    // typing replaces the selection instead of appending. The Escape binding
    // itself adds no focus transfer or autofocus.
    app.type_text("id:note-editor", "x")?;
    assert_eq!(editor_text(&app), "x");
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "onetwo");
    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "x");
    assert_eq!(fake.call_count(), 0);
    Ok(())
}

#[test]
fn window_prompt_escape_cancels_whole_round_both_dirty_tabs_kept_and_second_escape_noop()
-> Result<(), String> {
    let (mut app, fake) = start_localized_save("en", Vec::new())?;
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;
    let revision = view_text(&app, "id:note-revision");

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );

    app.press_key("escape")?;
    wait_prompt_gone(&mut app)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    assert_eq!(editor_text(&app), "two");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(fake.call_count(), 0);
    app.next_change(Duration::from_millis(20))?;
    assert!(
        !present(&app, "id:note-close-prompt")?,
        "cancel must consume the round without prompting for tab #2"
    );

    app.press_key("escape")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    assert_eq!(editor_text(&app), "two");
    assert_eq!(fake.call_count(), 0);
    Ok(())
}
