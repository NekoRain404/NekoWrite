use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

fn rename_begin(app: &mut Headless) -> Result<(), String> {
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    Ok(())
}

fn rename_set(app: &mut Headless, text: &str) -> Result<(), String> {
    app.clear("id:note-rename-input")?;
    if !text.is_empty() {
        app.paste("id:note-rename-input", &nsh_core::PasteEvent::new(text))?;
    }
    Ok(())
}

#[test]
fn close_prompt_blocks_both_cycle_keys_without_state_change() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt-title");
    cycle_next(&mut app)?;
    cycle_prev(&mut app)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), title);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn visible_home_panel_blocks_cycle_but_hidden_panel_after_tab_click_allows_cycle()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2 active
    go_home(&mut app)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    cycle_next(&mut app)?;
    cycle_prev(&mut app)?;
    assert!(present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:note-editor")?);
    assert!(present(&app, "id:note-tab-2")?);

    // Clicking a tab hides the Home panel while panel_open stays true; the
    // shortcut must still cycle from the document view.
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert!(!present(&app, "id:data-location-panel")?);
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    // Button semantics remain: tab buttons still switch directly.
    app.press("id:note-tab-2")?;
    wait_title(&mut app, "Untitled MDX")?;
    // Closing the last tab returns to Home; the panel still opens, proving
    // panel_open remained true while the document hid it.
    app.press("id:note-tab-close-2")?;
    wait_title(&mut app, "Untitled MD")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    app.wait_for("id:data-location-panel")?;
    assert!(present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:page-home")?);
    Ok(())
}

#[test]
fn rename_open_allows_switch_and_cancels_but_single_tab_noop_preserves_it() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2 active
    rename_begin(&mut app)?;
    rename_set(&mut app, "Uncommitted")?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert!(!present(&app, "id:note-rename-input")?);
    app.press("id:note-tab-2")?;
    wait_title(&mut app, "Untitled MDX")?;
    assert!(!present(&app, "id:note-rename-input")?);

    let mut single = start_headless()?;
    new_note(&mut single, false)?;
    rename_begin(&mut single)?;
    rename_set(&mut single, "Stay open")?;
    cycle_next(&mut single)?;
    cycle_prev(&mut single)?;
    assert!(present(&single, "id:note-rename-input")?);
    assert_eq!(
        single
            .screen()
            .input_field_text("id:note-rename-input")?
            .unwrap_or_default(),
        "Stay open"
    );
    single.press("id:note-rename-cancel")?;
    assert_eq!(view_text(&single, "id:note-doc-title"), "Untitled MD");
    Ok(())
}

#[test]
fn ime_pending_sets_status_and_preserves_composition_and_save_result() -> Result<(), String> {
    let (mut app, _fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?; // #1
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2 active
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    cycle_next(&mut app)?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    assert_eq!(editor_text(&app), "draft");
    app.compose("id:note-editor", "")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;

    let mut single = start_headless()?;
    new_note(&mut single, false)?;
    single.compose("id:note-editor", "ni")?;
    cycle_next(&mut single)?;
    assert_eq!(view_text(&single, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&single, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&single, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&single, "id:note-revision"), "Revision 0");
    single.compose("id:note-editor", "")?;
    assert_eq!(view_text(&single, "id:note-dirty-status"), CLEAN);
    Ok(())
}

#[test]
fn switch_clears_old_save_result_but_clicking_current_tab_keeps_its_existing_clear()
-> Result<(), String> {
    let (mut app, _fake) = crate::save_new::fake_app(vec![
        crate::save_copy::PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
        crate::save_copy::PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
    ])?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?; // #1
    paste(&mut app, "one")?;
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;
    assert!(!present(&app, "id:note-save-error")?);
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    // Existing button behavior on clicking the current active tab still
    // clears the transient save result (shared helper did not move it).
    app.press("id:note-tab-1")?;
    wait_until(
        &mut app,
        |app| !present(app, "id:note-save-error").unwrap_or(false),
        "current tab click clears save error",
    )?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "one");
    Ok(())
}

#[test]
fn reconciling_tab_can_be_switched_into_and_out_without_releasing_lock() -> Result<(), String> {
    let (mut app, fake) =
        crate::save_new::start_save_new_app(vec![crate::save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Unconfirmed,
        )])?;
    new_note(&mut app, false)?; // #1
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        crate::save_new::RECONCILING
    );
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2 active
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        crate::save_new::RECONCILING
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD ?");
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        crate::save_new::REASON_RECONCILING
    );
    app.press("id:note-tab-close-1")?;
    wait_text(
        &mut app,
        "id:note-close-blocked",
        crate::save_new::CLOSE_RECONCILING,
    )?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;
    assert!(!present(&app, "id:note-close-blocked")?);
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        crate::save_new::RECONCILING
    );
    assert_eq!(fake.call_count(), 1);
    Ok(())
}
