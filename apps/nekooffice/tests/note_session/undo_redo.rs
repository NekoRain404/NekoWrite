use super::*;
use std::time::Duration;

use crate::save_copy::{SUCCESS_TEXT, VALID_PATH, fake_app, save_to, wait_status};
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

#[path = "undo_redo/guards.rs"]
mod guards;
#[path = "undo_redo/session.rs"]
mod session;

const UNDO: &str = "Undo";
const REDO: &str = "Redo";
const DIRTY: &str = "Unsaved changes — memory only, not saved";
const CLEAN: &str = "No unsaved changes (memory only; not saved)";
const COMPOSING: &str = "Composition pending (preedit is not document text)";

fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn button_enabled(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().enabled(selector)
}

fn open_picked_copy(app: &mut Headless, name: &str, raw: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![PickedFile::new(
        name,
        "text/markdown",
        ImageData::new(raw.as_bytes().to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    assert!(
        layout.bounds.size.width.0 > 0.0 && layout.bounds.size.height.0 > 0.0,
        "{selector} must have nonzero bounds: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must stay inside 960x640: {bounds:?}"
    );
    Ok(())
}

fn wait_button(app: &mut Headless, selector: &str, expected: bool) -> Result<(), String> {
    wait_until(
        app,
        |app| app.screen().enabled(selector).unwrap_or(false) == expected,
        &format!("{selector} enabled == {expected}"),
    )
}

#[test]
fn undo_redo_buttons_walk_multiple_edits_with_monotonic_revision_and_dirty() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-undo"), UNDO);
    assert_eq!(view_text(&app, "id:note-redo"), REDO);
    assert!(!button_enabled(&app, "id:note-undo")?);
    assert!(!button_enabled(&app, "id:note-redo")?);
    assert!(app.press("id:note-undo").is_err());
    assert!(app.press("id:note-redo").is_err());
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");

    app.type_text("id:note-editor", "a")?;
    assert_eq!(editor_text(&app), "a");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    wait_button(&mut app, "id:note-undo", true)?;
    assert!(!button_enabled(&app, "id:note-redo")?);

    app.type_text("id:note-editor", "b")?;
    assert_eq!(editor_text(&app), "ab");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");

    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "a");
    assert_eq!(memory_source(&app), "a");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    wait_button(&mut app, "id:note-redo", true)?;

    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 4");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    wait_button(&mut app, "id:note-undo", false)?;
    assert!(button_enabled(&app, "id:note-redo")?);
    assert!(app.press("id:note-undo").is_err());
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 4");

    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "a");
    assert_eq!(memory_source(&app), "a");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 5");
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "ab");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 6");
    wait_button(&mut app, "id:note-redo", false)?;
    assert!(app.press("id:note-redo").is_err());

    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "a");
    app.type_text("id:note-editor", "c")?;
    assert_eq!(editor_text(&app), "ac");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    wait_button(&mut app, "id:note-redo", false)?;
    assert!(app.press("id:note-redo").is_err());
    assert_eq!(view_text(&app, "id:note-memory-source"), "ac");
    Ok(())
}

#[test]
fn opened_copy_undo_restores_assembled_prefix_and_memory_source() -> Result<(), String> {
    let mut app = start_headless()?;
    let raw = "---\ntitle: x\n---\nbody";
    open_picked_copy(&mut app, "copy.md", raw)?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(memory_source(&app), raw);
    assert!(present(&app, "id:note-open-copy-notice")?);
    assert!(!button_enabled(&app, "id:note-undo")?);
    assert!(!button_enabled(&app, "id:note-redo")?);

    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "body!");
    assert_eq!(memory_source(&app), format!("{raw}!"));
    wait_button(&mut app, "id:note-undo", true)?;

    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(memory_source(&app), raw);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(present(&app, "id:note-open-copy-notice")?);
    wait_button(&mut app, "id:note-redo", true)?;

    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "body!");
    assert_eq!(memory_source(&app), format!("{raw}!"));
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    Ok(())
}

#[test]
fn ime_preedit_is_not_recorded_commit_is_one_step_and_cancel_records_nothing() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert!(!button_enabled(&app, "id:note-undo")?);
    assert!(!button_enabled(&app, "id:note-redo")?);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    app.press_key("enter")?;
    assert_eq!(editor_text(&app), "ni");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "ni");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");

    let mut cancel = start_headless()?;
    new_note(&mut cancel, false)?;
    cancel.compose("id:note-editor", "ab")?;
    cancel.compose("id:note-editor", "")?;
    assert_eq!(editor_text(&cancel), "");
    assert_eq!(view_text(&cancel, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&cancel, "id:note-dirty-status"), CLEAN);
    assert!(!button_enabled(&cancel, "id:note-undo")?);
    assert!(!button_enabled(&cancel, "id:note-redo")?);

    let mut pending = start_headless()?;
    new_note(&mut pending, false)?;
    paste_editor(&mut pending, "base")?;
    wait_button(&mut pending, "id:note-undo", true)?;
    pending.compose("id:note-editor", "ni")?;
    assert!(!button_enabled(&pending, "id:note-undo")?);
    assert!(!button_enabled(&pending, "id:note-redo")?);
    assert!(pending.press("id:note-undo").is_err());
    assert!(!present(&pending, "id:note-history-error")?);
    assert_eq!(editor_text(&pending), "base");
    assert_eq!(view_text(&pending, "id:note-revision"), "Revision 1");
    pending.compose("id:note-editor", "")?;
    wait_button(&mut pending, "id:note-undo", true)?;
    pending.press("id:note-undo")?;
    assert_eq!(editor_text(&pending), "");
    Ok(())
}

#[test]
fn buttons_disabled_with_prompt_and_hidden_during_rename() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft")?;
    wait_button(&mut app, "id:note-undo", true)?;

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!button_enabled(&app, "id:note-undo")?);
    assert!(!button_enabled(&app, "id:note-redo")?);
    assert!(app.press("id:note-undo").is_err());
    assert_eq!(editor_text(&app), "draft");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    wait_button(&mut app, "id:note-undo", true)?;

    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    assert!(!present(&app, "id:note-undo")?);
    assert!(!present(&app, "id:note-redo")?);
    app.clear("id:note-rename-input")?;
    app.paste("id:note-rename-input", &PasteEvent::new("New title"))?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-doc-title"), "New title");
    assert_eq!(view_text(&app, "id:note-memory-source"), "");
    Ok(())
}

#[test]
fn tab_switch_close_new_and_save_copy_keep_or_drop_history() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1
    paste_editor(&mut app, "one")?;
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?; // #2
    paste_editor(&mut app, "two")?;
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "");
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    wait_button(&mut app, "id:note-undo", true)?;
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    app.press("id:note-tab-2")?;
    wait_button(&mut app, "id:note-redo", true)?;
    app.press("id:note-redo")?;
    assert_eq!(editor_text(&app), "two");

    app.press("id:note-tab-close-2")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #3 fresh history
    assert!(!button_enabled(&app, "id:note-undo")?);
    assert!(!button_enabled(&app, "id:note-redo")?);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");

    let (mut copy, fake) = fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    new_note(&mut copy, false)?;
    paste_editor(&mut copy, "body")?;
    wait_button(&mut copy, "id:note-undo", true)?;
    save_to(&mut copy, VALID_PATH)?;
    copy.press("id:note-save-copy")?;
    wait_status(&mut copy, SUCCESS_TEXT)?;
    wait_button(&mut copy, "id:note-undo", true)?;
    assert!(!present(&copy, "id:note-history-error")?);
    copy.press("id:note-undo")?;
    assert_eq!(editor_text(&copy), "");
    assert_eq!(fake.calls()[0].bytes, b"body");
    Ok(())
}

#[test]
fn undo_redo_controls_fit_960x640_and_leave_no_active_tab_controls() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-undo")?);
    assert!(!present(&app, "id:note-redo")?);
    new_note(&mut app, false)?;
    paste_editor(&mut app, "layout")?;
    assert_visible_layout(&app, "id:note-undo")?;
    assert_visible_layout(&app, "id:note-redo")?;
    app.press("id:note-undo")?;
    assert_visible_layout(&app, "id:note-undo")?;
    assert_visible_layout(&app, "id:note-redo")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-undo")?);
    assert!(!present(&app, "id:note-redo")?);
    Ok(())
}
