//! Recycle-bin note-session integration tests over the real Main window path.

#[path = "../trash_support/mod.rs"]
mod support;

#[path = "trash/delete.rs"]
mod delete;
#[path = "trash/move.rs"]
mod move_tests;
#[path = "trash/recover.rs"]
mod recover;
#[path = "trash/restore.rs"]
mod restore;

use std::sync::Arc;
use support::*;

use nsh_testing::Headless;

pub(super) fn start_root_app(
    tag: &str,
    provider: Option<Arc<dyn nekooffice_app::startup_migration::root_session::TrashProvider>>,
) -> Result<(Headless, std::path::PathBuf), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let mut app = start_app(&base, provider, fake_history())?;
    authorize_existing_root(&mut app)?;
    Ok((app, base))
}

pub(super) fn open_note(
    app: &mut Headless,
    base: &std::path::Path,
    relative: &str,
    bytes: &[u8],
) -> Result<std::path::PathBuf, String> {
    let path = write_root_file(base, relative, bytes);
    open_disk_file(app, &path)?;
    Ok(path)
}

pub(super) fn begin_confirm_move(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:note-editor")?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-confirm-dialog")?;
    Ok(())
}
