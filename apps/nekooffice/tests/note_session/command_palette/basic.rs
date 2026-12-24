use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

#[test]
fn opens_from_real_main_window_and_lists_four_reachable_commands() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    open_palette(&mut app)?;
    assert!(present(&app, INPUT)?);
    assert!(present(&app, NEW_MD)?);
    assert!(present(&app, SAVE)?);
    assert!(present(&app, CLOSE_TAB)?);
    assert!(present(&app, SEARCH_TABS)?);
    assert!(!present(&app, "id:command-palette-item-note.new-mdx")?);
    assert!(!present(&app, "id:command-palette-item-app.open-settings")?);
    assert_eq!(
        app.screen()
            .accessibility(Some(PALETTE))?
            .expect("dialog")
            .name,
        "Command palette"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(INPUT))?
            .expect("input")
            .name,
        "Type a command"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(NEW_MD))?
            .expect("new row")
            .name,
        "New Markdown (.md)"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(SAVE))?
            .expect("save row")
            .name,
        "Save"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(CLOSE_TAB))?
            .expect("close row")
            .name,
        "Close tab"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(SEARCH_TABS))?
            .expect("search row")
            .name,
        "Search open Markdown tabs"
    );
    assert_eq!(view_text(&app, "id:command-palette-close"), "Close");
    assert!(selected_is(&app, NEW_MD)?);
    assert!(app.screen().accessibility_state(NEW_MD)?.selected);
    assert_eq!(
        app.screen().active_descendant(INPUT)?,
        Some(app.screen().id(NEW_MD)?)
    );
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn filters_in_fixed_order_clamps_selection_and_enter_runs_new_then_focuses_editor()
-> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("old"))?;
    open_palette(&mut app)?;
    app.press_key("down")?;
    assert!(selected_is(&app, SAVE)?);
    app.press_key("down")?;
    assert!(selected_is(&app, CLOSE_TAB)?);
    app.press_key("down")?;
    assert!(selected_is(&app, SEARCH_TABS)?);
    app.press_key("down")?;
    assert!(selected_is(&app, SEARCH_TABS)?);
    app.press_key("up")?;
    assert!(selected_is(&app, CLOSE_TAB)?);

    app.type_text(INPUT, "new md")?;
    assert!(present(&app, NEW_MD)?);
    assert!(!present(&app, SAVE)?);
    assert!(selected_is(&app, NEW_MD)?);
    app.clear(INPUT)?;
    app.type_text(INPUT, "zzz")?;
    assert_eq!(
        view_text(&app, "id:command-palette-empty"),
        "No matching commands."
    );
    assert!(!present(&app, "id:command-palette-results")?);
    app.clear(INPUT)?;
    app.type_text(INPUT, "save")?;
    assert!(present(&app, SAVE)?);
    assert!(selected_is(&app, SAVE)?);
    app.clear(INPUT)?;
    assert!(selected_is(&app, SAVE)?);
    app.type_text(INPUT, "new")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.wait_for("id:note-tab-2")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "x");
    Ok(())
}

#[test]
fn save_command_runs_the_existing_save_flow_and_cancel_preserves_existing_feedback()
-> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_new::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    new_note(&mut app, false)?;
    crate::save_new::save_path(&mut app, crate::save_new::VALID_PATH)?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "save")?;
    app.press_key("enter")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    assert!(!present(&app, PALETTE)?);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(
        view_text(&app, "id:note-save-status"),
        crate::save_new::SAVED_STATUS
    );

    let mut cancel = start_headless()?;
    new_note(&mut cancel, false)?;
    cancel.on_pick_save_path(None)?;
    open_palette(&mut cancel)?;
    cancel.type_text(INPUT, "save")?;
    cancel.press_key("enter")?;
    cancel.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    cancel.wait_for("id:note-save-status")?;
    assert_eq!(
        view_text(&cancel, "id:note-save-status"),
        crate::save_new::DIALOG_CANCELLED
    );
    cancel.press_key("q")?;
    assert_eq!(editor_text(&cancel), "q");
    Ok(())
}

#[test]
fn close_command_closes_clean_tab_and_dirty_tab_keeps_existing_prompt() -> Result<(), String> {
    let mut clean = start_headless()?;
    clean.wait_for("id:page-home")?;
    clean.press("id:note-home-new-md")?;
    clean.wait_for("id:note-editor")?;
    open_palette(&mut clean)?;
    clean.type_text(INPUT, "close")?;
    clean.press_key("enter")?;
    clean.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    clean.wait_for("id:page-home")?;
    clean.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    // The last tab lands on Home and restores focus to the New MD control.
    clean.press_key("enter")?;
    clean.wait_for("id:note-editor")?;

    let mut dirty = start_headless()?;
    new_note(&mut dirty, false)?;
    dirty.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    open_palette(&mut dirty)?;
    dirty.type_text(INPUT, "close")?;
    dirty.press_key("enter")?;
    dirty.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    dirty.wait_for("id:note-close-prompt")?;
    assert_eq!(editor_text(&dirty), "draft");
    assert_eq!(view_text(&dirty, "id:note-tab-1"), "#1 Untitled MD •");
    // Existing inline close prompt leaves the editor focused; the palette
    // must not steal or lose that focus when handing off to the prompt.
    dirty.press_key("q")?;
    assert_eq!(editor_text(&dirty), "draftq");
    assert!(present(&dirty, "id:note-close-prompt")?);
    assert!(!present(&dirty, PALETTE)?);
    Ok(())
}

#[test]
fn search_command_closes_palette_and_opens_focused_search_overlay() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "search")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.wait_for("id:note-search-overlay")?;
    app.press_key("n")?;
    assert_eq!(
        app.screen().input_field_text("id:note-search-input")?,
        Some("n")
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn escape_backdrop_and_close_button_cancel_and_restore_origin_focus() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("body"))?;
    open_palette(&mut app)?;
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "bodyx");

    open_palette(&mut app)?;
    app.press("id:command-palette-close")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("y")?;
    assert_eq!(editor_text(&app), "bodyxy");

    use nsh_core::geometry::{point, px};
    open_palette(&mut app)?;
    app.press_at("id:command-palette-backdrop", point(px(20.0), px(20.0)))?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("z")?;
    assert_eq!(editor_text(&app), "bodyxyz");

    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    open_palette(&mut home)?;
    home.press_key("escape")?;
    home.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    home.press_key("enter")?;
    home.wait_for("id:note-editor")?;
    assert_eq!(view_text(&home, "id:note-tab-1"), "#1 Untitled MD");
    Ok(())
}

#[test]
fn close_command_focuses_the_neighbour_tab_after_clean_close() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "new")?;
    app.press_key("enter")?;
    app.wait_for("id:note-tab-2")?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "close")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    // #1 is active and focused; Tab reaches its close control.
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    Ok(())
}
