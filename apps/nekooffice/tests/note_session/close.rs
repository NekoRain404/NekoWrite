use super::*;
use nsh_core::PasteEvent;

const DIRTY: &str = "Unsaved changes — memory only, not saved";
const COMPOSING: &str = "Composition pending (preedit is not document text)";
const CLOSE_SAVE_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
const SAVE_PROMPT_REASON: &str = "Save is unavailable while a close prompt is open.";
const IME_PENDING: &str = "Finish (Enter) or cancel (Esc) the input method composition first.";
const TAB_CLOSED: &str = "Tab closed.";
const CANCELLED: &str = "Close cancelled — changes kept in memory.";
const CHANGED: &str =
    "Close cannot complete: the document changed while the prompt was open. Nothing was discarded.";

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

#[test]
fn single_dirty_prompt_exact_copy_save_disabled_cancel_then_discard() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    let rev = view_text(&app, "id:note-revision");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let expected_title = "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes.";
    assert_eq!(view_text(&app, "id:note-close-prompt"), expected_title);
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        expected_title
    );
    assert_eq!(view_text(&app, "id:note-close-save"), "Save (disabled)");
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.press("id:note-close-save").is_err());
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        CLOSE_SAVE_REASON
    );
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(editor_text(&app), "draft");

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(memory_source(&app), "draft");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-editor")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);
    Ok(())
}

#[test]
fn clean_tab_closes_without_prompt_and_neighbours_select_right_then_left_then_home()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-close-prompt")?);
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);

    // Right neighbour first when closing the active tab.
    let mut right = start_headless()?;
    new_note(&mut right, false)?; // #1 MD
    right.press("id:command-home")?;
    right.wait_for("id:page-home")?;
    new_note(&mut right, true)?; // #2 MDX
    right.press("id:note-tab-1")?;
    assert_eq!(view_text(&right, "id:note-doc-title"), "Untitled MD");
    right.press("id:note-tab-close-1")?;
    right.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    assert_eq!(view_text(&right, "id:note-doc-title"), "Untitled MDX");
    assert_eq!(view_text(&right, "id:note-tab-2"), "#2 Untitled MDX");

    // Left neighbour when there is no right one, then Home on the last tab.
    let mut left = start_headless()?;
    new_note(&mut left, false)?; // #1 MD
    left.press("id:command-home")?;
    left.wait_for("id:page-home")?;
    new_note(&mut left, true)?; // #2 MDX
    left.press("id:command-home")?;
    left.wait_for("id:page-home")?;
    new_note(&mut left, false)?; // #3 MD active
    assert_eq!(view_text(&left, "id:note-doc-title"), "Untitled MD");
    left.press("id:note-tab-close-3")?;
    left.wait_for_gone("id:note-tab-3", Duration::from_secs(2))?;
    assert_eq!(view_text(&left, "id:note-doc-title"), "Untitled MDX");
    left.press("id:note-tab-close-2")?;
    left.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    assert_eq!(view_text(&left, "id:note-doc-title"), "Untitled MD");
    left.press("id:note-tab-close-1")?;
    left.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    left.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn editing_the_prompted_tab_then_discard_reports_changed_and_keeps_everything() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let before = view_text(&app, "id:note-revision");
    app.type_text("id:note-editor", "!")?;
    assert_ne!(view_text(&app, "id:note-revision"), before);
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(editor_text(&app), "draft!");

    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-close-blocked", CHANGED)?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "draft!");
    assert_eq!(memory_source(&app), "draft!");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(!present(&app, "id:page-home")?);
    Ok(())
}

#[test]
fn modal_prompt_rejects_home_new_navigation_switch_and_other_close() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    // Close dirty background tab #1 from Home: Home controls must become modal.
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt");
    assert!(title.starts_with("Close #1 Untitled MD?"), "{title}");
    let _ = app.press("id:note-home-new-md");
    assert!(!present(&app, "id:note-tab-3")?);
    let _ = app.press("id:command-templates");
    assert!(!present(&app, "id:page-templates")?);
    let _ = app.press("id:command-home");
    assert!(present(&app, "id:page-home")?);
    let _ = app.press("id:note-tab-2");
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    Ok(())
}

#[test]
fn modal_prompt_rejects_check_panel_actions_and_preserves_them() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(present(&app, "id:note-tabs")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt");
    for selector in [
        "id:data-location-retry",
        "id:data-location-close",
        "id:data-location-cancel",
    ] {
        let _ = app.press(selector);
    }
    assert!(!present(&app, "id:data-location-panel")?);
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    assert!(present(&app, "id:note-tab-1")?);

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn non_target_editor_rejects_edits_while_target_prompt_is_live() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // tab 1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // tab 2 MDX active
    paste(&mut app, "two")?;
    let rev = view_text(&app, "id:note-revision");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "two");
    assert_eq!(memory_source(&app), "two");
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert!(!present(&app, "id:note-edit-error")?);
    let _ = app.press("id:note-tab-2");
    assert!(present(&app, "id:note-close-prompt")?);

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(memory_source(&app), "one");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn ctrl_s_uses_current_disabled_reason_while_prompt_open_without_changing_dirty_revision_or_prompt()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "x")?;
    let rev = view_text(&app, "id:note-revision");
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(view_text(&app, "id:note-save"), "Save (disabled)");
    assert_eq!(view_text(&app, "id:note-save-reason"), SAVE_PROMPT_REASON);
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), SAVE_PROMPT_REASON);
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn composition_pending_during_prompt_blocks_discard_with_ime_message_and_keeps_text()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "base")?;
    let rev = view_text(&app, "id:note-revision");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-close-blocked", IME_PENDING)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(editor_text(&app), "base");
    assert_eq!(memory_source(&app), "base");
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    app.compose("id:note-editor", "")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}
