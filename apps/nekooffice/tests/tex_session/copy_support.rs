use std::path::{Path, PathBuf};

use nekooffice_platform::SelectedFilePort;
use nsh_testing::Headless;

use super::support::*;
use super::*;

pub(super) fn copy_to(app: &mut Headless, path: &Path) -> Result<(), String> {
    app.on_pick_save_path(Some(path.to_path_buf()))?;
    Ok(())
}

pub(super) fn wait_copy_status(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:tex-save-copy-status")?;
    wait_text(app, "id:tex-save-copy-status", expected)?;
    assert!(!present(app, "id:tex-save-copy-error")?);
    assert!(!present(app, "id:tex-save-copy-pending")?);
    assert!(!present(app, "id:tex-save-copy-running")?);
    Ok(())
}

pub(super) fn wait_copy_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    app.wait_for("id:tex-save-copy-error")?;
    wait_text(app, "id:tex-save-copy-error", expected)?;
    assert!(!present(app, "id:tex-save-copy-status")?);
    assert!(!present(app, "id:tex-save-copy-pending")?);
    assert!(!present(app, "id:tex-save-copy-running")?);
    Ok(())
}

pub(super) fn start_english_with_copy_port(
    port: Arc<dyn SelectedFilePort>,
    ticket_seed: Option<u64>,
) -> Result<Headless, String> {
    start_full(
        Arc::new(FixedEnglish),
        960.0,
        640.0,
        ticket_seed,
        None,
        Some(port),
    )
}

pub(super) fn entries(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|error| error.to_string())? {
        names.push(
            entry
                .map_err(|error| error.to_string())?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    names.sort();
    Ok(names)
}

pub(super) fn unused_path() -> PathBuf {
    PathBuf::from("/tmp/nko-tex-copy-unused.tex")
}
