use super::*;
use std::time::Duration;

use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::file_dialog::FileRequest;

use super::save_copy::{
    FakePort, Gate, PortStep, ReleaseOnDrop, SUCCESS_TEXT, VALID_MDX_PATH, VALID_PATH, fake_app,
    open_copy, paste, save_to, start_save_app, wait_status,
};

pub(super) const PROMPT_LABEL: &str = "Save a copy…";
pub(super) const PENDING_TEXT: &str = "Waiting for a new file path…";
pub(super) const RUNNING_TEXT: &str = "Saving a copy…";
pub(super) const PROMPT_SINGLE_SUCCESS: &str = "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to close or Cancel to keep it.";
pub(super) const PROMPT_WINDOW_SUCCESS: &str = "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to continue closing or Cancel to keep it.";
pub(super) const CANCEL_STATUS: &str = "Save copy cancelled; no file was written.";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const CLOSE_SAVE_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
pub(super) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";

#[path = "close_prompt_copy/errors.rs"]
mod errors;
#[path = "close_prompt_copy/lifecycle.rs"]
mod lifecycle;

pub(super) fn wait_prompt_status(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-close-save-copy-status")?;
    wait_text(app, "id:note-close-save-copy-status", expected)?;
    assert!(!present(app, "id:note-close-save-copy-error")?);
    assert!(!present(app, "id:note-close-save-copy-pending")?);
    assert!(!present(app, "id:note-close-save-copy-running")?);
    assert_no_active_copy_controls(app)?;
    Ok(())
}

pub(super) fn wait_prompt_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-close-save-copy-error")?;
    wait_text(app, "id:note-close-save-copy-error", expected)?;
    assert!(!present(app, "id:note-close-save-copy-status")?);
    assert!(!present(app, "id:note-close-save-copy-pending")?);
    assert!(!present(app, "id:note-close-save-copy-running")?);
    assert_no_active_copy_controls(app)?;
    Ok(())
}

pub(super) fn assert_no_active_copy_controls(app: &Headless) -> Result<(), String> {
    for selector in [
        "id:note-save-copy",
        "id:note-save-copy-pending",
        "id:note-save-copy-running",
        "id:note-save-copy-status",
        "id:note-save-copy-error",
    ] {
        assert!(
            !present(app, selector)?,
            "{selector} must be hidden while a prompt is live"
        );
    }
    Ok(())
}

pub(super) fn dialog_requests(app: &Headless) -> Vec<nsh_core::file_dialog::SaveDialog> {
    app.screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect()
}

pub(super) fn pressed_prompt(app: &mut Headless, text: &str) -> Result<(), String> {
    new_note(app, false)?;
    paste(app, text)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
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
fn prompt_has_save_copy_button_and_keeps_existing_controls() -> Result<(), String> {
    let (mut app, _fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut app, "draft")?;
    assert_eq!(view_text(&app, "id:note-close-save-copy"), PROMPT_LABEL);
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert_eq!(view_text(&app, "id:note-close-save"), "Save (disabled)");
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        CLOSE_SAVE_REASON
    );
    assert_eq!(view_text(&app, "id:note-close-discard"), "Discard");
    assert_eq!(view_text(&app, "id:note-close-cancel"), "Cancel");
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert!(!present(&app, "id:note-close-save-copy-pending")?);
    assert!(!present(&app, "id:note-close-save-copy-running")?);
    assert!(!present(&app, "id:note-close-save-copy-status")?);
    assert!(!present(&app, "id:note-close-save-copy-error")?);
    assert_no_active_copy_controls(&app)?;
    Ok(())
}

#[test]
fn single_prompt_copy_writes_exact_bytes_and_keeps_prompt_and_tab_state() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt");
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, std::ffi::OsString::from(VALID_PATH));
    assert_eq!(calls[0].bytes, b"draft");
    assert_eq!(calls[0].attempt, 1);
    assert!(!calls[0].cancel.is_cancelled());
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert!(app.screen().enabled("id:note-close-save-copy")?);

    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(
        view_text(&app, "id:bootstrap-status"),
        "Close cancelled — changes kept in memory."
    );
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn background_single_prompt_targets_its_own_tab_kind_and_bytes() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;
    let revision_two = view_text(&app, "id:note-revision");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    assert_no_active_copy_controls(&app)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;

    let requests = dialog_requests(&app);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].title.as_deref(), Some("Save a copy"));
    assert_eq!(requests[0].button_label.as_deref(), Some("Save a copy"));
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(requests[0].filters[0].name, "Markdown");
    assert_eq!(requests[0].filters[0].extensions, vec!["md", "mdx"]);
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].bytes, b"one");
    assert_eq!(calls[0].target, std::ffi::OsString::from(VALID_PATH));
    assert_eq!(view_text(&app, "id:note-revision"), revision_two);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn window_multi_dirty_prompts_copy_each_prompt_target_without_cross_pollution() -> Result<(), String>
{
    let (mut app, fake) = fake_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    assert_no_active_copy_controls(&app)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_WINDOW_SUCCESS)?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );

    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "Close window with unsaved changes in #2 Untitled MDX?",
    )?;
    assert!(!present(&app, "id:note-close-save-copy-status")?);
    assert!(!present(&app, "id:note-close-save-copy-error")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    save_to(&mut app, VALID_MDX_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_WINDOW_SUCCESS)?;

    let requests = dialog_requests(&app);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(requests[1].file_name.as_deref(), Some("Untitled.mdx"));
    let calls = fake.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].bytes, b"one");
    assert_eq!(calls[1].bytes, b"two");
    assert_eq!(calls[0].target, std::ffi::OsString::from(VALID_PATH));
    assert_eq!(calls[1].target, std::ffi::OsString::from(VALID_MDX_PATH));
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn panel_open_single_prompt_copy_succeeds_on_background_target() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    paste(&mut app, "panel")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert_eq!(fake.calls()[0].bytes, b"panel");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn target_ime_pending_blocks_prompt_copy_while_active_ime_allows_window_target()
-> Result<(), String> {
    let (mut blocked, blocked_fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut blocked, "draft")?;
    blocked.compose("id:note-editor", "ni")?;
    blocked.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut blocked, IME_PENDING)?;
    assert_eq!(blocked_fake.call_count(), 0);
    assert!(blocked.screen().file_requests().is_empty());
    assert!(present(&blocked, "id:note-close-prompt")?);
    assert_eq!(blocked_fake.call_count(), 0);
    blocked.compose("id:note-editor", "")?;

    let (mut allowed, allowed_fake) =
        fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut allowed, false)?; // #1 MD
    paste(&mut allowed, "one")?;
    allowed.press("id:command-home")?;
    allowed.wait_for("id:page-home")?;
    new_note(&mut allowed, true)?; // #2 MDX active
    paste(&mut allowed, "two")?;
    allowed.press_window_close("main")?;
    allowed.wait_for("id:note-close-prompt")?;
    allowed.compose("id:note-editor", "ni")?;
    save_to(&mut allowed, VALID_PATH)?;
    allowed.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut allowed, PROMPT_WINDOW_SUCCESS)?;
    assert_eq!(allowed_fake.calls()[0].bytes, b"one");
    assert!(present(&allowed, "id:note-close-prompt")?);
    allowed.compose("id:note-editor", "")?;
    Ok(())
}

#[test]
fn prompt_copy_success_preserves_opened_copy_notice_dirty_revision_and_save_disabled()
-> Result<(), String> {
    let (mut app, fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    open_copy(&mut app, "source.md", "raw")?;
    app.clear("id:note-editor")?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("changed"))?;
    let revision = view_text(&app, "id:note-revision");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert!(present(&app, "id:note-close-prompt")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(fake.calls()[0].bytes, b"changed");
    Ok(())
}

#[test]
fn prompt_copy_controls_fit_960x640() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    pressed_prompt(&mut app, "layout")?;
    assert_visible_layout(&app, "id:note-close-save-copy")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_visible_layout(&app, "id:note-close-save-copy-running")?;
    gate.release();
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert_visible_layout(&app, "id:note-close-save-copy-status")?;
    Ok(())
}
