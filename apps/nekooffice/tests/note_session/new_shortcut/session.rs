use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

#[test]
fn home_ctrl_n_creates_untitled_md_with_full_initial_state() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert!(present(&app, "id:note-tabs")?);
    assert!(!present(&app, "id:page-home")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert_new_md_tab(&app, 1)?;
    Ok(())
}

#[test]
fn document_ctrl_n_is_serial_and_increments_display() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "first")?;
    let first_revision = view_text(&app, "id:note-revision");
    ctrl_n(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 3)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "first");
    assert_eq!(view_text(&app, "id:note-revision"), first_revision);
    Ok(())
}

#[test]
fn templates_ctrl_n_creates_document_and_returns_home_route() -> Result<(), String> {
    let mut app = start_headless()?;
    go_templates(&mut app)?;
    let selected = app
        .screen()
        .view_style("id:command-templates")?
        .expect("templates style")
        .background_color;
    let unselected = app
        .screen()
        .view_style("id:command-home")?
        .expect("home style")
        .background_color;
    assert_ne!(selected, unselected);
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert_new_md_tab(&app, 1)?;
    assert!(!present(&app, "id:page-templates")?);
    assert!(!present(&app, "id:page-home")?);
    assert_eq!(
        app.screen()
            .view_style("id:command-home")?
            .expect("home style")
            .background_color,
        selected
    );
    assert_eq!(
        app.screen()
            .view_style("id:command-templates")?
            .expect("templates style")
            .background_color,
        unselected
    );
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn old_dirty_mdx_tab_is_preserved_without_prompt() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, true)?;
    paste(&mut app, "mdx body")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MDX •");
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MDX •");
    assert!(!present(&app, "id:note-close-prompt")?);
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MDX")?;
    assert_eq!(editor_text(&app), "mdx body");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MDX •");
    Ok(())
}

#[test]
fn old_bound_tab_keeps_body_dirty_and_baseline_available() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "bound body")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    paste(&mut app, " newer")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(fake.call_count(), 1);
    assert!(!present(&app, "id:note-close-prompt")?);
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "bound body newer");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    assert_eq!(view_text(&app, "id:note-save"), "Save");
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn old_reconciling_tab_is_preserved_and_new_tab_is_allowed() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "unknown body")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD • ?");
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD • ?");
    assert_eq!(fake.call_count(), 1);
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    assert!(!app.screen().enabled("id:note-save")?);
    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn ctrl_n_cancels_uncommitted_rename_and_preserves_old_title_and_body() -> Result<(), String> {
    let mut app = start_headless()?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "old body")?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    app.paste(
        "id:note-rename-input",
        &nsh_core::PasteEvent::new("Uncommitted"),
    )?;
    app.compose("id:note-rename-input", "ni")?;
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    assert!(!present(&app, "id:note-rename-input")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "old body");
    assert!(!present(&app, "id:note-rename-input")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn new_tab_holds_no_lease_for_immediate_save() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "lease free")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(fake.calls()[0].bytes, b"lease free");
    Ok(())
}
