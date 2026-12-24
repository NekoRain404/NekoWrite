use super::*;
use nsh_core::picker::PickedFile;
use nsh_core::{ImageData, PasteEvent};

#[path = "tab_cycle/basic.rs"]
mod basic;
#[path = "tab_cycle/guards.rs"]
mod guards;
#[path = "tab_cycle/pending.rs"]
mod pending;
#[path = "tab_cycle/session.rs"]
mod session;

pub(super) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const COMPOSING: &str = "Composition pending (preedit is not document text)";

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

pub(super) fn cycle_next(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+tab")
}

pub(super) fn cycle_prev(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+shift+tab")
}

pub(super) fn wait_title(app: &mut Headless, expected: &str) -> Result<(), String> {
    wait_text(app, "id:note-doc-title", expected)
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

pub(super) fn bounds_snapshot(
    app: &Headless,
    selector: &str,
) -> Result<(f64, f64, f64, f64), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    let bounds = layout.bounds;
    Ok((
        bounds.origin.x.0 as f64,
        bounds.origin.y.0 as f64,
        bounds.size.width.0 as f64,
        bounds.size.height.0 as f64,
    ))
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
