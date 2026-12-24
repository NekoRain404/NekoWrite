use super::*;
use nsh_core::PasteEvent;

const DIRTY: &str = "Unsaved changes — memory only, not saved";
const CLOSE_SAVE_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
const CANCELLED: &str = "Close cancelled — changes kept in memory.";
const RECHECK: &str =
    "Close cannot complete: the window changed while the prompt was open. Nothing was discarded.";

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn main_closed(app: &mut Headless) -> Result<bool, String> {
    wait_until(
        app,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "main window to close",
    )?;
    Ok(!app.window_ids()?.contains(&"main".to_owned()))
}

#[test]
fn window_close_no_tabs_or_clean_tabs_closes_directly_without_prompt() -> Result<(), String> {
    let mut empty = start_headless()?;
    empty.wait_for("id:page-home")?;
    empty.press_window_close("main")?;
    assert!(main_closed(&mut empty)?);
    assert!(empty.quit());
    assert!(!present(&empty, "id:note-close-prompt")?);

    let mut clean = start_headless()?;
    new_note(&mut clean, false)?;
    clean.press("id:command-home")?;
    clean.wait_for("id:page-home")?;
    new_note(&mut clean, true)?;
    clean.press_window_close("main")?;
    assert!(main_closed(&mut clean)?);
    assert!(clean.quit());
    assert!(!present(&clean, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn window_close_dirty_prompt_exact_copy_cancel_and_discard() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    let title = "Close window with unsaved changes in #1 Untitled MD?";
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), title);
    assert_eq!(view_text(&app, "id:note-close-save"), "Save (disabled)");
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.press("id:note-close-save").is_err());
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        CLOSE_SAVE_REASON
    );
    assert!(app.window_ids()?.contains(&"main".to_owned()));

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(editor_text(&app), "draft");

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    assert!(main_closed(&mut app)?);
    assert!(app.quit());
    Ok(())
}

#[test]
fn window_close_multi_dirty_intermediate_discard_keeps_tabs_until_cancel_or_done()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "Close window with unsaved changes in #2 Untitled MDX?",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "one");
    app.press("id:note-tab-2")?;
    assert_eq!(editor_text(&app), "two");

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    assert!(main_closed(&mut app)?);
    assert!(app.quit());
    Ok(())
}

#[test]
fn window_close_edit_affected_clean_tab_during_prompt_fails_final_review_and_keeps_all()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1 MD clean
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX dirty
    paste(&mut app, "dirty")?;
    app.press("id:note-tab-1")?; // active clean #1 while #2 prompts
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt"),
        "Close window with unsaved changes in #2 Untitled MDX?"
    );
    let before = view_text(&app, "id:note-revision");
    app.type_text("id:note-editor", "late")?;
    assert_ne!(view_text(&app, "id:note-revision"), before);
    assert!(present(&app, "id:note-close-prompt")?);
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-close-blocked", RECHECK)?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!app.quit());
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(editor_text(&app), "late");
    assert_eq!(memory_source(&app), "late");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn window_prompt_is_modal_and_repeated_close_requests_are_ignored() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt");
    assert_eq!(
        title,
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    let _ = app.press("id:command-templates");
    assert!(!present(&app, "id:page-templates")?);
    let _ = app.press("id:note-home-new-md");
    assert!(!present(&app, "id:note-tab-2")?);
    let _ = app.press("id:note-tab-close-1");
    let _ = app.press("id:note-tab-1");
    assert!(present(&app, "id:note-close-prompt")?);
    app.press_window_close("main")?;
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(&app, "id:note-tab-1")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    for selector in ["id:data-location-retry", "id:data-location-close"] {
        let _ = app.press(selector);
    }
    assert!(!present(&app, "id:data-location-panel")?);
    assert!(present(&app, "id:note-close-prompt")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:data-location-panel")?;
    Ok(())
}
