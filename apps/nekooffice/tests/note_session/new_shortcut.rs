use super::*;

#[path = "new_shortcut/guards.rs"]
mod guards;
#[path = "new_shortcut/keys.rs"]
mod keys;
#[path = "new_shortcut/session.rs"]
mod session;

pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const DIRTY_BOUND: &str = "Unsaved changes — not saved to file.";
pub(super) const RECONCILING: &str = "Save result unconfirmed — saving and closing are blocked.";
pub(super) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(super) const NEW_FAILED: &str =
    "Could not open a new memory tab: the in-memory document sequence is exhausted.";
pub(super) const CLOSE_RECONCILING: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";
pub(super) const SAVE_RUNNING: &str = "Saving…";
pub(super) const REASON_RECONCILING: &str =
    "Saving is blocked because a previous save result could not be confirmed.";

pub(super) fn ctrl_n(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+n")
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(text))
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

pub(super) fn assert_new_md_tab(app: &Headless, display: u64) -> Result<(), String> {
    let tab = format!("id:note-tab-{display}");
    assert_eq!(view_text(app, &tab), format!("#{display} Untitled MD"));
    assert_eq!(view_text(app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(app), "");
    assert_eq!(memory_source(app), "");
    assert_eq!(view_text(app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(app, "id:note-dirty-status"), CLEAN);
    assert_eq!(
        view_text(app, "id:note-memory-source-title"),
        "Memory source (not saved)"
    );
    assert_eq!(view_text(app, "id:note-save"), "Save…");
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(app, "id:note-save-reason")?);
    assert!(!present(app, "id:note-save-error")?);
    assert!(!present(app, "id:note-save-status")?);
    assert!(!present(app, "id:note-save-running")?);
    assert!(!present(app, "id:note-save-pending")?);
    assert!(!present(app, "id:note-open-disk-notice")?);
    assert!(!present(app, "id:note-open-copy-notice")?);
    for selector in [
        "id:note-save-copy-pending",
        "id:note-save-copy-running",
        "id:note-save-copy-status",
        "id:note-save-copy-error",
        "id:note-open-pending",
        "id:note-open-reading",
        "id:note-open-status",
        "id:note-open-error",
        "id:note-new-failed",
    ] {
        assert!(!present(app, selector)?, "{selector}");
    }
    assert_eq!(view_text(app, "id:bootstrap-status"), "");
    assert!(!app.screen().enabled("id:note-undo")?);
    assert!(!app.screen().enabled("id:note-redo")?);
    Ok(())
}
