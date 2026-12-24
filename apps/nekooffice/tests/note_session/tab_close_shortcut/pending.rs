use super::*;
use crate::open_disk::{READING, ReadStep, fixture_snapshot, start_disk_app, unique_dir};
use nekooffice_platform::SelectedFileReadOutcome;
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;
use std::path::PathBuf;

// The public Home flow cannot co-hold an active document and pending open:
// activating a tab runs finish_active_tab_change/invalidate_open first. The
// active-document memory/disk pairs (Ctrl+W vs ×, late drop, no new tab) are
// locked by the private Headless probes in
// `note::note_window::tests::active_document_open_pending_memory_disk_key_and_button_match_in_headless`.

#[test]
fn public_tab_activation_cancels_pending_before_active_ctrl_w_path() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    go_home(&mut app)?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(app.pending_pick().is_some());
    app.answer_pick(vec![PickedFile::new(
        "late.md",
        "text/markdown",
        ImageData::new(b"late".to_vec()),
    )])?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    ctrl_w(&mut app)?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);
    Ok(())
}

#[test]
fn ctrl_w_keeps_pending_disk_reading_without_active_document_and_opens_late() -> Result<(), String>
{
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "late.md", b"disk body");
    let gate = crate::save_copy::Gate::new();
    let parts = start_disk_app(
        vec![ReadStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileReadOutcome::Read(snapshot),
        }],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    new_note(&mut app, false)?;
    paste(&mut app, "kept")?;
    go_home(&mut app)?;
    app.on_pick_paths(vec![PathBuf::from(path)])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-reading", READING)?;
    assert!(parts.read.wait_calls(1, Duration::from_secs(5)));
    ctrl_w(&mut app)?;
    assert!(present(&app, "id:note-open-reading")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!parts.read.calls()[0].cancel.is_cancelled());
    assert!(window_alive(&mut app)?);
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 late.md");
    assert_eq!(editor_text(&app), "disk body");
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}
