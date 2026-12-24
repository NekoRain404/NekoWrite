use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;

#[test]
fn ctrl_w_closes_clean_active_with_right_left_home_and_preserves_background() -> Result<(), String>
{
    let mut single = start_headless()?;
    new_note(&mut single, false)?;
    ctrl_w(&mut single)?;
    assert!(!present(&single, "id:note-tab-1")?);
    assert!(!present(&single, "id:note-editor")?);
    assert!(!present(&single, "id:note-close-prompt")?);
    single.wait_for("id:page-home")?;
    assert_eq!(view_text(&single, "id:bootstrap-status"), TAB_CLOSED);
    assert!(window_alive(&mut single)?);
    assert!(!single.quit());

    let mut app = start_headless()?;
    three_named_tabs(&mut app)?;
    go_home(&mut app)?;
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "one.md")?;
    ctrl_w(&mut app)?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    wait_title(&mut app, "two.mdx")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 two.mdx");
    assert_eq!(view_text(&app, "id:note-tab-3"), "#3 three.md");
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);
    app.press("id:note-tab-3")?;
    wait_title(&mut app, "three.md")?;
    assert_eq!(editor_text(&app), "three body");
    ctrl_w(&mut app)?;
    wait_title(&mut app, "two.mdx")?;
    assert!(!present(&app, "id:note-tab-3")?);
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 two.mdx");
    ctrl_w(&mut app)?;
    app.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);
    assert!(window_alive(&mut app)?);
    Ok(())
}

#[test]
fn ctrl_w_noops_without_active_document_and_keeps_pending_picker() -> Result<(), String> {
    let mut empty = start_headless()?;
    empty.wait_for("id:page-home")?;
    ctrl_w(&mut empty)?;
    assert!(present(&empty, "id:page-home")?);
    assert!(!present(&empty, "id:note-tab-1")?);
    assert!(!present(&empty, "id:note-close-prompt")?);
    // Exact close_requests == 0 is asserted in the private Headless probes;
    // a phantom request would already have closed this window.
    assert!(window_alive(&mut empty)?);
    empty.press_window_close("main")?;
    wait_main_closed(&mut empty)?;
    assert!(empty.quit());

    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    assert!(present(&app, "id:note-tab-1")?);
    ctrl_w(&mut app)?;
    assert!(present(&app, "id:page-home")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(window_alive(&mut app)?);

    go_templates(&mut app)?;
    ctrl_w(&mut app)?;
    assert!(present(&app, "id:page-templates")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(window_alive(&mut app)?);

    go_home(&mut app)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    ctrl_w(&mut app)?;
    assert!(present(&app, "id:data-location-panel")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(window_alive(&mut app)?);
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;

    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    ctrl_w(&mut app)?;
    assert!(present(&app, "id:note-open-pending")?);
    assert!(app.pending_pick().is_some());
    assert!(present(&app, "id:note-tab-1")?);
    assert!(window_alive(&mut app)?);
    app.answer_pick(vec![PickedFile::new(
        "late.md",
        "text/markdown",
        ImageData::new(b"late".to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 late.md");
    assert!(present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn editor_focus_ctrl_w_does_not_emit_w_and_other_shortcuts_survive() -> Result<(), String> {
    let mut focused = start_headless()?;
    new_note(&mut focused, false)?;
    paste(&mut focused, "body")?;
    let revision = view_text(&focused, "id:note-revision");
    assert_eq!(revision, "Revision 1");
    ctrl_w(&mut focused)?;
    focused.wait_for("id:note-close-prompt")?;
    assert_eq!(editor_text(&focused), "body");
    assert_eq!(memory_source(&focused), "body");
    assert_eq!(view_text(&focused, "id:note-revision"), revision);
    assert_eq!(view_text(&focused, "id:note-dirty-status"), DIRTY);
    focused.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut focused)?;
    assert_eq!(view_text(&focused, "id:bootstrap-status"), CANCELLED);

    let mut plain = start_headless()?;
    new_note(&mut plain, false)?;
    paste(&mut plain, "body")?;
    plain.press_key("tab")?;
    plain.press_key("x")?;
    assert_eq!(editor_text(&plain), "body");
    assert_eq!(view_text(&plain, "id:note-revision"), "Revision 1");
    plain.press_key("shift+tab")?;
    plain.press_key("y")?;
    assert_eq!(editor_text(&plain), "bodyy");
    assert_eq!(view_text(&plain, "id:note-revision"), "Revision 2");

    let mut cycling = start_headless()?;
    two_named_tabs(&mut cycling)?;
    wait_title(&mut cycling, "two.md")?;
    cycling.press_key("mod+tab")?;
    wait_title(&mut cycling, "one.md")?;
    assert!(present(&cycling, "id:note-tab-2")?);
    cycling.press_key("mod+shift+tab")?;
    wait_title(&mut cycling, "two.md")?;
    assert!(present(&cycling, "id:note-tab-1")?);

    let (mut saving, _fake) =
        crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Created,
        )])?;
    saving.wait_for("id:page-home")?;
    new_note(&mut saving, false)?;
    paste(&mut saving, "one")?;
    crate::save_new::save_path(&mut saving, crate::save_copy::VALID_PATH)?;
    saving.press_key("mod+s")?;
    crate::save_new::wait_save_status(&mut saving, crate::save_new::SAVED_STATUS)?;
    assert!(present(&saving, "id:note-tab-1")?);
    assert!(!present(&saving, "id:note-close-prompt")?);
    assert!(window_alive(&mut saving)?);
    Ok(())
}

#[test]
fn close_button_and_ctrl_w_match_and_prompt_stays_inside_960x640() -> Result<(), String> {
    let mut button_clean = start_headless()?;
    two_named_tabs(&mut button_clean)?;
    button_clean.press("id:note-tab-1")?;
    wait_title(&mut button_clean, "one.md")?;
    button_clean.press("id:note-tab-close-1")?;
    button_clean.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    wait_title(&mut button_clean, "two.md")?;
    let button_clean_result = (
        view_text(&button_clean, "id:note-tab-2"),
        view_text(&button_clean, "id:bootstrap-status"),
    );

    let mut key_clean = start_headless()?;
    two_named_tabs(&mut key_clean)?;
    key_clean.press("id:note-tab-1")?;
    wait_title(&mut key_clean, "one.md")?;
    ctrl_w(&mut key_clean)?;
    key_clean.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    wait_title(&mut key_clean, "two.md")?;
    assert_eq!(
        (
            view_text(&key_clean, "id:note-tab-2"),
            view_text(&key_clean, "id:bootstrap-status"),
        ),
        button_clean_result
    );

    let mut button_prompt = start_headless()?;
    new_note(&mut button_prompt, false)?;
    paste(&mut button_prompt, "draft")?;
    button_prompt.press("id:note-tab-close-1")?;
    button_prompt.wait_for("id:note-close-prompt")?;
    let button_prompt_result = (
        view_text(&button_prompt, "id:note-close-prompt"),
        view_text(&button_prompt, "id:note-close-prompt-title"),
        view_text(&button_prompt, "id:note-close-save"),
        view_text(&button_prompt, "id:note-close-save-reason"),
        view_text(&button_prompt, "id:note-close-save-copy"),
        editor_text(&button_prompt),
        view_text(&button_prompt, "id:note-revision"),
    );

    let mut key_prompt = start_headless()?;
    new_note(&mut key_prompt, false)?;
    paste(&mut key_prompt, "draft")?;
    ctrl_w(&mut key_prompt)?;
    key_prompt.wait_for("id:note-close-prompt")?;
    let key_prompt_result = (
        view_text(&key_prompt, "id:note-close-prompt"),
        view_text(&key_prompt, "id:note-close-prompt-title"),
        view_text(&key_prompt, "id:note-close-save"),
        view_text(&key_prompt, "id:note-close-save-reason"),
        view_text(&key_prompt, "id:note-close-save-copy"),
        editor_text(&key_prompt),
        view_text(&key_prompt, "id:note-revision"),
    );
    assert_eq!(key_prompt_result, button_prompt_result);
    assert_eq!(key_prompt_result.0, PROMPT_TITLE);
    assert_eq!(key_prompt_result.2, "Save (disabled)");
    assert!(!key_prompt.screen().enabled("id:note-close-save")?);
    assert_eq!(key_prompt_result.3, CLOSE_SAVE_REASON);
    for selector in [
        "id:note-close-prompt",
        "id:note-editor",
        "id:note-save",
        "id:note-close-save-copy",
    ] {
        assert_visible_layout(&key_prompt, selector)?;
    }
    button_prompt.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut button_prompt)?;
    key_prompt.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut key_prompt)?;
    assert_eq!(
        view_text(&key_prompt, "id:bootstrap-status"),
        view_text(&button_prompt, "id:bootstrap-status")
    );
    Ok(())
}

#[test]
fn ctrl_w_leaves_window_alive_and_system_window_close_still_works() -> Result<(), String> {
    let mut app = start_headless()?;
    two_named_tabs(&mut app)?;
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "one.md")?;
    ctrl_w(&mut app)?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    wait_title(&mut app, "two.md")?;
    assert!(window_alive(&mut app)?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!app.quit());
    // close_requests stays 0 after the clean close as well; exact counter
    // equality is locked in the private Headless probes.

    app.press_window_close("main")?;
    wait_main_closed(&mut app)?;
    assert!(!window_alive(&mut app)?);
    assert!(app.quit());
    Ok(())
}
