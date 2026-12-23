use super::*;
use std::time::Duration;

use crate::save_copy::{
    Gate, PortStep, ReleaseOnDrop, SUCCESS_TEXT, VALID_PATH, fake_app, save_to, wait_status,
};
use nekooffice_platform::SelectedFileWriteOutcome;

#[test]
fn tab_switch_navigation_and_templates_cancel_uncommitted_rename() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1 MD
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Uncommitted")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-rename-input")?);
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_rename_form_closed(&app, "Untitled MD")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");

    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Templates")?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_rename_form_closed(&app, "Untitled MD")?;

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Switched")?;
    app.press("id:note-tab-2")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    assert!(!present(&app, "id:note-rename-input")?);
    app.press("id:note-tab-1")?;
    assert_rename_form_closed(&app, "Untitled MD")?;
    Ok(())
}

#[test]
fn close_prompt_window_close_and_clean_close_cancel_rename() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft")?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Committed too late")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-rename-input")?);
    assert!(!present(&app, "id:note-rename")?);
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes."
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Untitled MD")?;

    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Window typed")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-rename-input")?);
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Untitled MD")?;

    let mut clean = start_headless()?;
    new_note(&mut clean, false)?;
    begin_rename(&mut clean)?;
    set_rename_text(&mut clean, "Close clean")?;
    clean.press("id:note-tab-close-1")?;
    clean.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    clean.wait_for("id:page-home")?;
    assert!(!present(&clean, "id:note-close-prompt")?);
    assert!(!present(&clean, "id:note-rename-input")?);
    Ok(())
}

#[test]
fn new_note_open_file_and_check_panel_leave_rename_unsubmitted() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Old tab")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    assert_rename_form_closed(&app, "Untitled MD")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    app.press("id:note-tab-1")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");

    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Before check")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:note-rename-input")?);
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_rename_form_closed(&app, "Untitled MD")?;

    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Before open")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_picked_copy(&mut app, "dir/opened.md", "opened body")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "opened.md");
    assert!(!present(&app, "id:note-rename-input")?);
    begin_rename(&mut app)?;
    assert_eq!(rename_text(&app), "opened.md");
    Ok(())
}

#[test]
fn prompt_ime_and_open_pending_hide_rename_button() -> Result<(), String> {
    let mut prompt = start_headless()?;
    new_note(&mut prompt, false)?;
    paste_editor(&mut prompt, "draft")?;
    prompt.press("id:note-tab-close-1")?;
    prompt.wait_for("id:note-close-prompt")?;
    assert!(!present(&prompt, "id:note-rename")?);
    assert!(!present(&prompt, "id:note-rename-input")?);
    prompt.press("id:note-close-cancel")?;
    prompt.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&prompt, "id:note-rename")?);

    let mut ime = start_headless()?;
    new_note(&mut ime, false)?;
    ime.compose("id:note-editor", "ni")?;
    assert!(!present(&ime, "id:note-rename")?);
    ime.compose("id:note-editor", "")?;
    assert!(present(&ime, "id:note-rename")?);

    let mut open = start_headless()?;
    open.wait_for("id:page-home")?;
    open.answer_picks_myself();
    open.press("id:note-home-open-file")?;
    open.wait_for("id:note-open-pending")?;
    assert!(!present(&open, "id:note-rename")?);
    open.answer_pick(Vec::new())?;
    wait_text(
        &mut open,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    Ok(())
}

#[test]
fn save_copy_start_cancels_rename_and_pending_hides_button_and_keeps_suggested_name()
-> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "body")?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Uncommitted")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert!(!present(&app, "id:note-rename")?);
    assert!(!present(&app, "id:note-rename-input")?);
    assert_rename_form_closed(&app, "Untitled MD")?;
    gate.release();
    wait_status(&mut app, SUCCESS_TEXT)?;
    assert!(present(&app, "id:note-rename")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    let requests: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            nsh_core::file_dialog::FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(fake.calls()[0].bytes, b"body");
    Ok(())
}

#[test]
fn cancelled_rename_reentry_shows_raw_and_old_text_does_not_leak() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Old typed")?;
    set_rename_text(&mut app, "")?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, EMPTY_ERROR)?;
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Untitled MD")?;
    begin_rename(&mut app)?;
    assert_eq!(rename_text(&app), "Untitled MD");
    assert!(!present(&app, "id:note-rename-error")?);
    set_rename_text(&mut app, "Fresh")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Fresh")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Fresh");
    Ok(())
}
