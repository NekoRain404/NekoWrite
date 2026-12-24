use super::*;
use std::path::PathBuf;
use std::time::Duration;

use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;

use crate::open_disk::{
    FakeReadPort, ReadStep, click_disk_open, fixture_snapshot, start_disk_app, unique_dir,
};
use crate::save_copy::FakePort;
use crate::save_copy::{Gate, PortStep, ReleaseOnDrop, VALID_PATH};
use crate::save_existing::{FakeExistingPort, FakeReplacePort};

const COMPOSING: &str = "Composition pending (preedit is not document text)";
const COPY_BUSY: &str = "Another copy operation is still finishing; no file was written.";

#[test]
fn prompt_blocks_and_preserves_prompt_body_revision_and_feedback() -> Result<(), String> {
    let mut app = start_headless()?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt-title");
    ctrl_n(&mut app)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), title);
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn save_worker_pending_blocks_without_cancelling_or_adding_tab() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVE_RUNNING);
    ctrl_n(&mut app)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(present(&app, "id:note-save-running")?);
    assert_eq!(fake.call_count(), 1);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    gate.release();
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    assert!(!present(&app, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn memory_open_pending_blocks_and_keeps_late_pick() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    ctrl_n(&mut app)?;
    assert!(present(&app, "id:note-open-pending")?);
    assert!(app.pending_pick().is_some());
    assert!(!present(&app, "id:note-tab-1")?);
    app.answer_pick(vec![PickedFile::new(
        "late.md",
        "text/markdown",
        ImageData::new(b"late".to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 late.md");
    assert_eq!(editor_text(&app), "late");
    Ok(())
}

#[test]
fn disk_reading_pending_blocks_and_preserves_late_result() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "disk.md", b"disk body");
    let gate = Gate::new();
    let parts = start_disk_app(
        vec![ReadStep::Blocked {
            gate: gate.clone(),
            outcome: nekooffice_platform::SelectedFileReadOutcome::Read(snapshot),
        }],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    click_disk_open(&mut app, &path)?;
    app.wait_for("id:note-open-reading")?;
    assert!(parts.read.wait_calls(1, Duration::from_secs(5)));
    ctrl_n(&mut app)?;
    assert!(present(&app, "id:note-open-reading")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(parts.read.call_count(), 1);
    gate.release();
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 disk.md");
    assert_eq!(editor_text(&app), "disk body");
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(parts.existing.call_count(), 0);
    assert_eq!(parts.replace.call_count(), 0);
    Ok(())
}

#[test]
fn save_copy_pending_blocks_without_cancelling_or_adding_tab() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_copy::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    app.on_pick_save_path(Some(PathBuf::from(VALID_PATH)))?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_n(&mut app)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(present(&app, "id:note-save-copy-running")?);
    assert_eq!(fake.call_count(), 1);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    gate.release();
    app.wait_for("id:note-save-copy-status")?;
    assert!(!present(&app, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn visible_location_and_settings_panels_block_until_closed() -> Result<(), String> {
    let mut location = start_headless()?;
    location.wait_for("id:page-home")?;
    location.press("id:check-data-locations")?;
    location.wait_for("id:data-location-panel")?;
    ctrl_n(&mut location)?;
    assert!(present(&location, "id:data-location-panel")?);
    assert!(!present(&location, "id:note-tab-1")?);
    location.press("id:data-location-close")?;
    location.wait_for("id:page-home")?;
    ctrl_n(&mut location)?;
    location.wait_for("id:note-editor")?;
    assert_new_md_tab(&location, 1)?;

    let mut settings = start_headless()?;
    settings.wait_for("id:page-home")?;
    settings.press("id:settings-open")?;
    settings.wait_for("id:settings-panel")?;
    ctrl_n(&mut settings)?;
    assert!(present(&settings, "id:settings-panel")?);
    assert!(!present(&settings, "id:note-tab-1")?);
    settings.press("id:settings-close")?;
    settings.wait_for_gone("id:settings-panel", Duration::from_secs(2))?;
    ctrl_n(&mut settings)?;
    settings.wait_for("id:note-editor")?;
    assert_new_md_tab(&settings, 1)?;
    Ok(())
}

// app_root-reachable hidden stale panel case: a Home panel opened, then a tab
// clicked while `panel_open` stays true. The Templates variant cannot be
// constructed through app_root because command-templates clears panel_open;
// its helper-level coverage is in note_new_shortcut.rs's private probe.
#[test]
fn hidden_stale_panel_does_not_block_document_view() -> Result<(), String> {
    let mut app = start_headless()?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    go_home(&mut app)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:data-location-panel")?);
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert_new_md_tab(&app, 2)?;
    assert!(!present(&app, "id:data-location-panel")?);
    Ok(())
}

#[test]
fn ime_pending_blocks_and_writes_status_without_losing_body() -> Result<(), String> {
    let mut app = start_headless()?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "base")?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    ctrl_n(&mut app)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    app.compose("id:note-editor", "")?;
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    Ok(())
}

#[test]
fn save_pending_precedes_ime_pending_without_writing_ime_status() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "body")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.compose("id:note-editor", "ni")?;
    let status_before = view_text(&app, "id:bootstrap-status");
    ctrl_n(&mut app)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(present(&app, "id:note-save-running")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), status_before);
    assert_ne!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    gate.release();
    app.wait_for("id:note-save-status")?;
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn sequence_exhausted_sets_status_and_preserves_new_failed_state() -> Result<(), String> {
    let mut fresh = start_with_note_seed(u64::MAX, 0)?;
    fresh.wait_for("id:page-home")?;
    ctrl_n(&mut fresh)?;
    assert!(present(&fresh, "id:page-home")?);
    assert!(!present(&fresh, "id:note-tab-1")?);
    assert!(!present(&fresh, "id:note-editor")?);
    assert_eq!(view_text(&fresh, "id:bootstrap-status"), NEW_FAILED);
    assert!(!present(&fresh, "id:note-new-failed")?);

    let mut leftover = start_with_note_seed(u64::MAX, 0)?;
    leftover.wait_for("id:page-home")?;
    leftover.press("id:note-home-new-md")?;
    leftover.wait_for("id:note-new-failed")?;
    assert_eq!(view_text(&leftover, "id:note-new-failed"), NEW_FAILED);
    assert!(!present(&leftover, "id:note-tab-1")?);
    ctrl_n(&mut leftover)?;
    assert_eq!(view_text(&leftover, "id:bootstrap-status"), NEW_FAILED);
    assert_eq!(view_text(&leftover, "id:note-new-failed"), NEW_FAILED);
    assert!(!present(&leftover, "id:note-tab-1")?);
    assert!(present(&leftover, "id:page-home")?);
    Ok(())
}

// Pinned nsh-testing 0.10.1 answers FileRequest::SaveDialog inside the same
// press step, so app_root cannot hold SavePhase::DialogPending for a second
// key step. Helper-level DialogPending blocking is in note_new_shortcut.rs;
// this public path covers the subsequent dialog cancellation being operable.
#[test]
fn app_root_save_dialog_cancel_then_ctrl_n_is_operable() -> Result<(), String> {
    let mut app = start_headless()?;
    app.on_pick_save_path(None)?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    app.press("id:note-save")?;
    wait_text(
        &mut app,
        "id:note-save-status",
        "Save cancelled; no file was written.",
    )?;
    assert!(!present(&app, "id:note-tab-2")?);
    ctrl_n(&mut app)?;
    assert_new_md_tab(&app, 2)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn lease_busy_has_no_independent_gate_for_ctrl_n() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_copy::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    app.on_pick_save_path(Some(PathBuf::from(VALID_PATH)))?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    go_home(&mut app)?;
    assert!(!present(&app, "id:note-save-copy-running")?);
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "");
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "Another file operation is still finishing; try again after it returns."
    );
    assert_eq!(fake.call_count(), 1);
    app.press("id:note-save-copy")?;
    wait_text(&mut app, "id:note-save-copy-error", COPY_BUSY)?;
    assert_eq!(fake.call_count(), 1);
    gate.release();
    Ok(())
}

#[test]
fn ctrl_n_never_calls_file_ports_or_dialogs() -> Result<(), String> {
    let selected = FakePort::new(Vec::new());
    let existing = FakeExistingPort::new(Vec::new());
    let replace = FakeReplacePort::new(Vec::new());
    let read = FakeReadPort::new(Vec::new());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(selected.clone()))
        .with_existing_file_port(Arc::new(existing.clone()))
        .with_existing_file_replace_port(Arc::new(replace.clone()))
        .with_selected_file_read_port(Arc::new(read.clone()));
    let mut app = start_with_props(props)?;
    app.wait_for("id:page-home")?;
    ctrl_n(&mut app)?;
    app.wait_for("id:note-editor")?;
    assert_new_md_tab(&app, 1)?;
    assert_eq!(selected.call_count(), 0);
    assert_eq!(existing.call_count(), 0);
    assert_eq!(replace.call_count(), 0);
    assert_eq!(read.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    Ok(())
}
