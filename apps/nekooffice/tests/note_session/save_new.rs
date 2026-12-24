use super::*;
use std::time::Duration;

use nekooffice_platform::{SelectedFilePort, SelectedFileWriteOutcome};
use nsh_core::PasteEvent;
use nsh_core::file_dialog::{FileRequest, SaveDialog};

#[path = "save_new/flow.rs"]
mod flow;
#[path = "save_new/guards.rs"]
mod guards;

pub(super) use super::save_copy::{
    FakePort, Gate, PortStep, ReleaseOnDrop, fake_app, open_copy, save_to, start_save_app,
};
pub(super) use super::save_copy::{SUCCESS_TEXT, VALID_MDX_PATH, VALID_PATH};

pub(super) const SAVE_AVAILABLE: &str = "Save…";
pub(super) const SAVE_DISABLED: &str = "Save (disabled)";
pub(super) const SAVE_PENDING: &str = "Waiting for a save location…";
pub(super) const SAVE_RUNNING: &str = "Saving…";
pub(super) const SAVED_STATUS: &str = "Saved to the selected file.";
pub(super) const STILL_DIRTY_STATUS: &str =
    "Saved the captured version; newer edits are still unsaved.";
pub(super) const DIALOG_CANCELLED: &str = "Save cancelled; no file was written.";
pub(super) const DIALOG_FAILED: &str = "The save dialog is unavailable; no file was written.";
pub(super) const PATH_INVALID: &str =
    "The selected path cannot be used as a new file; no file was written.";
pub(super) const EXTENSION: &str =
    "The selected file name must end in .md or .mdx; no file was written.";
pub(super) const FORMAT_MISMATCH: &str =
    "The selected file name does not match this document's format; no file was written.";
pub(super) const TOO_LARGE: &str =
    "The note is larger than the 8 MiB save limit; no file was written.";
pub(super) const TARGET_EXISTS: &str = "The selected file already exists; nothing was overwritten.";
pub(super) const TARGET_CONFLICT: &str =
    "The selected path could not be safely used as a new file; nothing was overwritten or written.";
pub(super) const PARENT_MISSING: &str =
    "The selected file's folder no longer exists; no file was written.";
pub(super) const PARENT_NOT_DIRECTORY: &str =
    "The selected file's parent is not a directory; no file was written.";
pub(super) const SYMLINK: &str = "The selected path is a symlink or contains a symlink; it was not followed and no file was written.";
pub(super) const PERMISSION: &str =
    "The selected folder could not be written: permission denied; no file was written.";
pub(super) const UNSUPPORTED: &str = "The required safe create-only open is not supported here; no fallback was attempted and no file was written.";
pub(super) const OS_ERROR: &str =
    "The file could not be saved because of an operating-system error; no file was created.";
pub(super) const CANCELLED_PREPUBLISH: &str =
    "Saving was cancelled before the file was created; no file was written.";
pub(super) const NOT_PUBLISHED: &str = "The file could not be saved; no file was created.";
pub(super) const TICKET_EXHAUSTED: &str =
    "Could not start saving because the in-memory ticket is exhausted; no file was written.";
pub(super) const UNKNOWN: &str = "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.";
pub(super) const WORKER_PANIC: &str = "The save worker stopped unexpectedly. The file may or may not have been created; saving and closing are blocked because the result is unknown.";

pub(super) const BOUND_CLEAN: &str = "No unsaved changes (saved to file).";
pub(super) const BOUND_DIRTY: &str = "Unsaved changes — not saved to file.";
pub(super) const RECONCILING: &str = "Save result unconfirmed — saving and closing are blocked.";
pub(super) const TARGETLESS_CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const TARGETLESS_DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const COMPOSING: &str = "Composition pending (preedit is not document text)";

pub(super) const REASON_SAVE_PENDING: &str = "A save is already in progress.";
pub(super) const REASON_COPY_PENDING: &str =
    "Save is unavailable while another file operation is in progress.";
pub(super) const REASON_LEASE_BUSY: &str =
    "Another file operation is still finishing; try again after it returns.";
pub(super) const REASON_RECONCILING: &str =
    "Saving is blocked because a previous save result could not be confirmed.";
pub(super) const REASON_BOUND_CLEAN: &str = "No unsaved changes.";
pub(super) const BOUND_SAVE_OS_ERROR: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(super) const IME_REASON: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(super) const CLOSE_PENDING: &str =
    "Close cannot complete while a save is in progress; wait for the save to finish.";
pub(super) const CLOSE_RECONCILING: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";
pub(super) const CLOSE_TARGETLESS_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
pub(super) const CLOSE_BOUND_REASON: &str =
    "Saving changes to an existing file is not available from the close prompt; use Save a copy.";
pub(super) const OPEN_COPY_NOTICE: &str = "Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.";

pub(super) fn wait_save_status(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-save-status")?;
    wait_text(app, "id:note-save-status", expected)?;
    assert!(!present(app, "id:note-save-error")?);
    assert!(!present(app, "id:note-save-pending")?);
    assert!(!present(app, "id:note-save-running")?);
    Ok(())
}

pub(super) fn wait_save_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:note-save-error")?;
    wait_text(app, "id:note-save-error", expected)?;
    assert!(!present(app, "id:note-save-status")?);
    assert!(!present(app, "id:note-save-pending")?);
    assert!(!present(app, "id:note-save-running")?);
    Ok(())
}

pub(super) fn dialog_requests(app: &Headless) -> Vec<SaveDialog> {
    app.screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect()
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

pub(super) fn save_path(app: &mut Headless, path: &str) -> Result<(), String> {
    save_to(app, path)
}

pub(super) fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

pub(super) fn start_save_new_app(steps: Vec<PortStep>) -> Result<(Headless, FakePort), String> {
    fake_app(steps)
}

pub(super) fn start_with_default_port() -> Result<Headless, String> {
    start_headless()
}
