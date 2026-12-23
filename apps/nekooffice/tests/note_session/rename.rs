use super::*;
use std::ffi::OsStr;
use std::time::Duration;

use nekooffice_migration::escape_inventory_display;
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

#[path = "rename/lifecycle.rs"]
mod lifecycle;
#[path = "rename/pure.rs"]
mod pure;

pub(super) const RENAME_LABEL: &str = "Rename…";
pub(super) const RENAME_INPUT_LABEL: &str = "Document title";
pub(super) const RENAME_CONFIRM_LABEL: &str = "Save title";
pub(super) const RENAME_CANCEL_LABEL: &str = "Cancel";
pub(super) const EMPTY_ERROR: &str = "Enter a title; the title was not changed.";
pub(super) const TOO_LONG_ERROR: &str = "The title is too long; the title was not changed.";
pub(super) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const SAVE_REASON: &str =
    "Save is unavailable: no document target or storage is connected in this memory-only slice.";

pub(super) fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

pub(super) fn rename_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-rename-input")
        .expect("one rename input")
        .unwrap_or("")
        .to_owned()
}

pub(super) fn set_rename_text(app: &mut Headless, text: &str) -> Result<(), String> {
    app.clear("id:note-rename-input")?;
    if !text.is_empty() {
        app.paste("id:note-rename-input", &PasteEvent::new(text))?;
    }
    Ok(())
}

pub(super) fn begin_rename(app: &mut Headless) -> Result<(), String> {
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    Ok(())
}

pub(super) fn assert_rename_form_open(app: &Headless) -> Result<(), String> {
    assert!(present(app, "id:note-rename-input")?);
    assert!(present(app, "id:note-rename-confirm")?);
    assert!(present(app, "id:note-rename-cancel")?);
    assert!(!present(app, "id:note-doc-title")?);
    assert!(!present(app, "id:note-rename")?);
    Ok(())
}

pub(super) fn assert_rename_form_closed(app: &Headless, title: &str) -> Result<(), String> {
    assert!(!present(app, "id:note-rename-input")?);
    assert!(!present(app, "id:note-rename-confirm")?);
    assert!(!present(app, "id:note-rename-cancel")?);
    assert!(!present(app, "id:note-rename-error")?);
    assert!(present(app, "id:note-doc-title")?);
    assert_eq!(view_text(app, "id:note-doc-title"), title);
    Ok(())
}

pub(super) fn wait_rename_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-rename-error")?;
    wait_text(app, "id:note-rename-error", expected)?;
    Ok(())
}

pub(super) fn open_picked_copy(app: &mut Headless, name: &str, raw: &str) -> Result<(), String> {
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

pub(super) fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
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

#[test]
fn rename_updates_doc_title_tab_and_next_prompt_while_preserving_body_state() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "body")?;
    let revision = view_text(&app, "id:note-revision");
    assert_eq!(view_text(&app, "id:note-rename"), RENAME_LABEL);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    begin_rename(&mut app)?;
    assert_rename_form_open(&app)?;
    assert_eq!(rename_text(&app), "Untitled MD");
    let input = app
        .screen()
        .accessibility(Some("id:note-rename-input"))?
        .expect("rename input accessibility");
    assert_eq!(input.name, RENAME_INPUT_LABEL);
    assert_eq!(
        view_text(&app, "id:note-rename-confirm"),
        RENAME_CONFIRM_LABEL
    );
    assert_eq!(
        view_text(&app, "id:note-rename-cancel"),
        RENAME_CANCEL_LABEL
    );
    set_rename_text(&mut app, "Renamed")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Renamed")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Renamed •");
    assert_eq!(editor_text(&app), "body");
    assert_eq!(memory_source(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-save"), "Save (disabled)");
    assert_eq!(view_text(&app, "id:note-save-reason"), SAVE_REASON);
    assert!(app.screen().enabled("id:note-rename")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close #1 Renamed? Unsaved changes will be lost when this tab closes."
    );
    assert!(!present(&app, "id:note-rename")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Renamed");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(editor_text(&app), "body");
    Ok(())
}

#[test]
fn raw_title_is_escaped_once_for_display_and_prefilled_raw_on_reentry() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    let raw = "A\\bad\u{0001}\u{202E}";
    let expected = escape_inventory_display(OsStr::new(raw));
    assert_eq!(expected, "A\\\\bad\\x01\\u{202E}");
    set_rename_text(&mut app, raw)?;
    assert_eq!(rename_text(&app), raw);
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, &expected)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), format!("#1 {expected}"));
    assert!(!view_text(&app, "id:note-doc-title").contains("\\\\u"));

    begin_rename(&mut app)?;
    assert_eq!(
        rename_text(&app),
        raw,
        "reentry prefills raw, not escaped display"
    );
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, &expected)?;
    paste_editor(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        format!("Close #1 {expected}? Unsaved changes will be lost when this tab closes.")
    );
    Ok(())
}

#[test]
fn empty_and_too_long_errors_keep_input_and_edit_clears_error() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "")?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, EMPTY_ERROR)?;
    assert_eq!(rename_text(&app), "");
    assert!(present(&app, "id:note-rename-input")?);
    assert!(!present(&app, "id:note-doc-title")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");

    app.type_text("id:note-rename-input", "x")?;
    assert!(!present(&app, "id:note-rename-error")?);
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "x")?;

    begin_rename(&mut app)?;
    let too_long = "a".repeat(256);
    set_rename_text(&mut app, &too_long)?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, TOO_LONG_ERROR)?;
    assert_eq!(rename_text(&app), too_long);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 x");
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "x")?;
    Ok(())
}

#[test]
fn ime_composition_on_rename_input_or_target_editor_blocks_confirm_without_change()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Pending title")?;
    app.compose("id:note-rename-input", "ni")?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, IME_PENDING)?;
    assert_eq!(rename_text(&app), "Pending title");
    assert!(!present(&app, "id:note-doc-title")?);
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Untitled MD")?;

    begin_rename(&mut app)?;
    set_rename_text(&mut app, "After compose")?;
    app.compose("id:note-editor", "ni")?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, IME_PENDING)?;
    assert_eq!(rename_text(&app), "After compose");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD…");
    app.compose("id:note-editor", "")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "After compose")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 After compose");
    Ok(())
}

#[test]
fn rename_form_is_mutually_exclusive_with_doc_title_and_reachable_at_960x640() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    assert_visible_layout(&app, "id:note-rename")?;
    assert_visible_layout(&app, "id:note-doc-title")?;
    begin_rename(&mut app)?;
    assert_rename_form_open(&app)?;
    for selector in [
        "id:note-rename-input",
        "id:note-rename-confirm",
        "id:note-rename-cancel",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    set_rename_text(&mut app, "")?;
    app.press("id:note-rename-confirm")?;
    wait_rename_error(&mut app, EMPTY_ERROR)?;
    assert_visible_layout(&app, "id:note-rename-error")?;
    assert!(!present(&app, "id:note-doc-title")?);
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, "Untitled MD")?;
    Ok(())
}

#[test]
fn opened_copy_prefills_raw_basename_and_success_keeps_opened_copy_state() -> Result<(), String> {
    let mut app = start_headless()?;
    let raw_name = "dir/bad\u{202E}\u{0001}name.md";
    let raw_basename = "bad\u{202E}\u{0001}name.md";
    let initial_display = escape_inventory_display(OsStr::new(raw_basename));
    open_picked_copy(&mut app, raw_name, "body")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), initial_display);
    assert!(present(&app, "id:note-open-copy-notice")?);
    begin_rename(&mut app)?;
    assert_eq!(rename_text(&app), raw_basename);
    set_rename_text(&mut app, "renamed\\\u{202E}.md")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    let expected = escape_inventory_display(OsStr::new("renamed\\\u{202E}.md"));
    assert_rename_form_closed(&app, &expected)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), format!("#1 {expected}"));
    let close = app
        .screen()
        .accessibility(Some("id:note-tab-close-1"))?
        .expect("close button accessibility");
    assert_eq!(close.name, format!("Close #1 {expected}"));
    assert_ne!(close.name, format!("Close #1 {initial_display}"));
    assert!(present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(editor_text(&app), "body");
    assert_eq!(memory_source(&app), "body");
    assert_eq!(view_text(&app, "id:note-save"), "Save (disabled)");
    Ok(())
}

#[test]
fn renamed_tab_close_button_accessible_name_tracks_new_display_with_control_bidi()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    begin_rename(&mut app)?;
    let raw = "bad\\\u{202E}\u{0001}";
    let expected = escape_inventory_display(OsStr::new(raw));
    set_rename_text(&mut app, raw)?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_rename_form_closed(&app, &expected)?;
    let close = app
        .screen()
        .accessibility(Some("id:note-tab-close-1"))?
        .expect("close button accessible node");
    assert_eq!(close.name, format!("Close #1 {expected}"));
    assert_ne!(close.name, "Close #1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-1"), format!("#1 {expected}"));
    assert!(present(&app, "id:note-tab-close-1")?);
    assert_visible_layout(&app, "id:note-tab-close-1")?;
    assert!(app.screen().count("text:×")? >= 1);
    paste_editor(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        format!("Close #1 {expected}? Unsaved changes will be lost when this tab closes.")
    );
    Ok(())
}

#[test]
fn duplicate_renamed_titles_use_correct_numbers_in_window_and_single_prompts() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1 MD
    paste_editor(&mut app, "one")?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "same")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste_editor(&mut app, "two")?;
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "same")?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 same •");

    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close #1 same? Unsaved changes will be lost when this tab closes."
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 same?"
    );
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "Close window with unsaved changes in #2 same?",
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    Ok(())
}
