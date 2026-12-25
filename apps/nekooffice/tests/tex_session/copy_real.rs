use super::copy_support::*;
use super::overwrite_support::ReplaceFixture;
use super::support::*;
use nekooffice_platform::{
    LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
};
use std::sync::Arc;

const COPY_SAVED: &str = "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.";
const SAVED_FIRST: &str = "Saved to the selected file.";
const SAVED_OVERWRITE: &str = "Saved to the file.";
const EXISTS: &str = "The selected file already exists; nothing was overwritten.";
const NOT_CREATED: &str = "The copy could not be written; no new file was created.";

#[test]
fn real_port_copy_writes_exact_bytes_and_leaves_unbound_source_unchanged() -> Result<(), String> {
    let fixture = ReplaceFixture::new("copy-real-source")?;
    let source_path = fixture.path("source.tex");
    let raw = "\u{feff}\\unknown{文}\r\nline\rlast\nno-final".as_bytes();
    std::fs::write(&source_path, raw).map_err(|error| error.to_string())?;
    let source_mtime = std::fs::metadata(&source_path)
        .and_then(|meta| meta.modified())
        .map_err(|error| error.to_string())?;
    let target = fixture.path("copy.tex");
    let dir = target.parent().expect("fixture dir").to_path_buf();

    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("source.tex", raw)])?;
    app.wait_for("id:tex-editor")?;
    copy_to(&mut app, &target)?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;

    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        raw
    );
    assert_eq!(
        std::fs::read(&source_path).map_err(|error| error.to_string())?,
        raw
    );
    assert_eq!(
        std::fs::metadata(&source_path)
            .and_then(|meta| meta.modified())
            .map_err(|error| error.to_string())?,
        source_mtime
    );
    assert_eq!(entries(&dir)?, vec!["copy.tex", "source.tex"]);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 source.tex");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(text(&app, "id:tex-save"), "Save…");
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn real_port_refuses_existing_target_and_missing_parent() -> Result<(), String> {
    let fixture = ReplaceFixture::new("copy-real-refuse")?;
    let existing = fixture.path("existing.tex");
    let dir = existing.parent().expect("fixture dir").to_path_buf();
    std::fs::write(&existing, b"original-bytes").map_err(|error| error.to_string())?;

    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    new_tex(&mut app)?;
    paste(&mut app, "replacement")?;
    copy_to(&mut app, &existing)?;
    app.press("id:tex-save-copy")?;
    wait_copy_error(&mut app, EXISTS)?;
    assert_eq!(
        std::fs::read(&existing).map_err(|error| error.to_string())?,
        b"original-bytes"
    );
    assert_eq!(entries(&dir)?, vec!["existing.tex"]);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(present(&app, "id:tex-source-badge")?);

    let missing = fixture.path("missing/copy.tex");
    copy_to(&mut app, &missing)?;
    app.press("id:tex-save-copy")?;
    wait_copy_error(&mut app, NOT_CREATED)?;
    assert_eq!(entries(&dir)?, vec!["existing.tex"]);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn real_bound_clean_copy_keeps_binding_and_later_save_overwrites_original_target()
-> Result<(), String> {
    let fixture = ReplaceFixture::new("copy-real-bound")?;
    let target1 = fixture.path("target1.tex");
    let target2 = fixture.path("target2.tex");
    let dir = target1.parent().expect("fixture dir").to_path_buf();
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(LinuxExistingFileReplacePort::new()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    copy_to(&mut app, &target1)?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");

    copy_to(&mut app, &target2)?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(
        std::fs::read(&target1).map_err(|error| error.to_string())?,
        b"body"
    );
    assert_eq!(
        std::fs::read(&target2).map_err(|error| error.to_string())?,
        b"body"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 target1.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");

    paste(&mut app, "later")?;
    assert!(enabled(&app, "id:tex-save")?);
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(
        std::fs::read(&target1).map_err(|error| error.to_string())?,
        b"bodylater"
    );
    assert_eq!(
        std::fs::read(&target2).map_err(|error| error.to_string())?,
        b"body"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 target1.tex");
    assert_eq!(entries(&dir)?, vec!["target1.tex", "target2.tex"]);
    Ok(())
}

#[test]
fn real_port_copy_of_empty_tex_writes_zero_bytes() -> Result<(), String> {
    let fixture = ReplaceFixture::new("copy-real-empty")?;
    let target = fixture.path("empty.tex");
    let dir = target.parent().expect("fixture dir").to_path_buf();
    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    new_tex(&mut app)?;
    copy_to(&mut app, &target)?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        b""
    );
    assert_eq!(entries(&dir)?, vec!["empty.tex"]);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(text(&app, "id:tex-save"), "Save…");
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}
