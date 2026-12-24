use super::*;
use std::time::Duration;

use nekooffice_platform::SelectedFileWriteOutcome;

use crate::save_copy::{Gate, PortStep, ReleaseOnDrop, VALID_PATH};

#[test]
fn plain_n_key_and_type_text_work_while_ctrl_n_never_inserts_literal_n() -> Result<(), String> {
    let mut app = start_headless()?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    app.type_text("id:note-editor", "")?;
    app.press_key("n")?;
    assert_eq!(editor_text(&app), "n");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert!(!present(&app, "id:note-tab-2")?);
    app.press_key("n")?;
    assert_eq!(editor_text(&app), "nn");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert!(!present(&app, "id:note-tab-2")?);
    app.type_text("id:note-editor", "n")?;
    assert_eq!(editor_text(&app), "nnn");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-tab-1")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "nnn");
    app.press("id:note-tab-2")?;
    wait_title(&mut app, "Untitled MD")?;
    app.type_text("id:note-editor", "n")?;
    assert_eq!(editor_text(&app), "n");
    Ok(())
}

#[test]
fn blocked_ctrl_n_does_not_type_n_in_prompt_or_save_pending() -> Result<(), String> {
    let mut prompt = start_headless()?;
    ctrl_n(&mut prompt)?;
    prompt.wait_for("id:note-editor")?;
    paste(&mut prompt, "draft")?;
    prompt.press("id:note-tab-close-1")?;
    prompt.wait_for("id:note-close-prompt")?;
    ctrl_n(&mut prompt)?;
    assert_eq!(editor_text(&prompt), "draft");
    assert_eq!(view_text(&prompt, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&prompt, "id:note-tab-2")?);
    prompt.press("id:note-close-cancel")?;
    prompt.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&prompt), "draft");

    let gate = Gate::new();
    let (mut saving, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    ctrl_n(&mut saving)?;
    saving.wait_for("id:note-editor")?;
    paste(&mut saving, "body")?;
    crate::save_new::save_path(&mut saving, VALID_PATH)?;
    saving.press("id:note-save")?;
    saving.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    saving.type_text("id:note-editor", "!")?;
    let before = editor_text(&saving);
    ctrl_n(&mut saving)?;
    assert_eq!(editor_text(&saving), before);
    assert_eq!(view_text(&saving, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&saving, "id:note-tab-2")?);
    gate.release();
    saving.wait_for("id:note-save-status")?;
    Ok(())
}

#[test]
fn ctrl_shift_n_does_not_create_or_insert_text() -> Result<(), String> {
    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    home.press_key("mod+shift+n")?;
    assert!(present(&home, "id:page-home")?);
    assert!(!present(&home, "id:note-tab-1")?);
    assert!(!present(&home, "id:note-editor")?);

    let mut focused = start_headless()?;
    ctrl_n(&mut focused)?;
    focused.wait_for("id:note-editor")?;
    paste(&mut focused, "body")?;
    focused.press_key("mod+shift+n")?;
    assert_eq!(editor_text(&focused), "body");
    assert_eq!(view_text(&focused, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&focused, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn blocked_home_panel_and_open_pending_do_not_type_n() -> Result<(), String> {
    let mut panel = start_headless()?;
    panel.wait_for("id:page-home")?;
    panel.press("id:check-data-locations")?;
    panel.wait_for("id:data-location-panel")?;
    ctrl_n(&mut panel)?;
    assert!(present(&panel, "id:data-location-panel")?);
    assert!(!present(&panel, "id:note-tab-1")?);

    let mut open = start_headless()?;
    open.wait_for("id:page-home")?;
    open.answer_picks_myself();
    open.press("id:note-home-open-file")?;
    open.wait_for("id:note-open-pending")?;
    ctrl_n(&mut open)?;
    assert!(present(&open, "id:note-open-pending")?);
    assert!(!present(&open, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn independent_ctrl_n_presses_create_one_tab_each() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    ctrl_n(&mut app)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-3"), "");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "");
    Ok(())
}

// NSH 0.10.1 `Headless::hold_key` sends the first non-repeat press and then
// `repeats` repeat=true events; `Keymap` maps repeat && !binding.repeat to
// `KeyMatch::Held` (nsh-core keymap.rs ~1161), consuming the repeat without
// firing the handler. So one held Ctrl+N creates exactly one tab.
#[test]
fn hold_key_repeat_fires_ctrl_n_once_and_never_inserts_literal_n() -> Result<(), String> {
    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    home.hold_key("mod+n", 3)?;
    assert_eq!(view_text(&home, "id:note-tab-1"), "#1 Untitled MD");
    assert!(!present(&home, "id:note-tab-2")?);
    assert_eq!(editor_text(&home), "");
    assert_eq!(view_text(&home, "id:note-revision"), "Revision 0");

    let mut focused = start_headless()?;
    ctrl_n(&mut focused)?;
    focused.wait_for("id:note-editor")?;
    paste(&mut focused, "base")?;
    focused.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&focused), "base!");
    focused.hold_key("mod+n", 3)?;
    assert_eq!(view_text(&focused, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&focused, "id:note-tab-2"), "#2 Untitled MD");
    assert!(!present(&focused, "id:note-tab-3")?);
    assert_eq!(editor_text(&focused), "");
    assert_eq!(view_text(&focused, "id:note-revision"), "Revision 0");
    focused.press("id:note-tab-1")?;
    wait_title(&mut focused, "Untitled MD")?;
    assert_eq!(editor_text(&focused), "base!");
    assert_eq!(view_text(&focused, "id:note-revision"), "Revision 2");
    Ok(())
}
