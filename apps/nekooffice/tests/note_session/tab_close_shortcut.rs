use super::*;
use nsh_core::picker::PickedFile;
use nsh_core::{ImageData, PasteEvent};
use std::time::Duration;

#[path = "tab_close_shortcut/basic.rs"]
mod basic;
#[path = "tab_close_shortcut/dirty.rs"]
mod dirty;
#[path = "tab_close_shortcut/pending.rs"]
mod pending;

pub(super) const TAB_CLOSED: &str = "Tab closed.";
pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const COMPOSING: &str = "Composition pending (preedit is not document text)";
pub(super) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(super) const CANCELLED: &str = "Close cancelled — changes kept in memory.";
pub(super) const CHANGED: &str =
    "Close cannot complete: the document changed while the prompt was open. Nothing was discarded.";
pub(super) const CLOSE_PENDING: &str =
    "Close cannot complete while a save is in progress; wait for the save to finish.";
pub(super) const CLOSE_RECONCILING: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";
pub(super) const CLOSE_SAVE_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
pub(super) const PROMPT_TITLE: &str =
    "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes.";

pub(super) fn ctrl_w(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+w")
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

pub(super) fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub(super) fn go_templates(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    Ok(())
}

pub(super) fn wait_title(app: &mut Headless, expected: &str) -> Result<(), String> {
    wait_text(app, "id:note-doc-title", expected)
}

pub(super) fn window_alive(app: &mut Headless) -> Result<bool, String> {
    Ok(app.window_ids()?.iter().any(|id| id == "main"))
}

pub(super) fn wait_main_closed(app: &mut Headless) -> Result<(), String> {
    wait_until(
        app,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "main window to close",
    )
}

pub(super) fn open_named_copy(app: &mut Headless, name: &str, body: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![PickedFile::new(
        name,
        "text/markdown",
        ImageData::new(body.as_bytes().to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

pub(super) fn three_named_tabs(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    open_named_copy(app, "one.md", "one body")?;
    go_home(app)?;
    open_named_copy(app, "two.mdx", "two body")?;
    go_home(app)?;
    open_named_copy(app, "three.md", "three body")?;
    Ok(())
}

pub(super) fn two_named_tabs(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    open_named_copy(app, "one.md", "one body")?;
    go_home(app)?;
    open_named_copy(app, "two.md", "two body")?;
    Ok(())
}

pub(super) fn begin_rename(app: &mut Headless, text: &str) -> Result<(), String> {
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    if !text.is_empty() {
        app.paste("id:note-rename-input", &PasteEvent::new(text))?;
    }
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

pub(super) fn wait_prompt_gone(app: &mut Headless) -> Result<(), String> {
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))
}
