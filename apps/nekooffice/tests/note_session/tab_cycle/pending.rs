use super::*;
use crate::save_copy::{Gate, PortStep, ReleaseOnDrop, VALID_MDX_PATH, VALID_PATH};
use nekooffice_platform::{
    ExistingFileCheckOutcome, SelectedFileReadOutcome, SelectedFileWriteOutcome,
};
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn open_pending_memory_picker_switch_cancels_and_drops_late_pick() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2
    go_home(&mut app)?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![PickedFile::new(
        "late.md",
        "text/markdown",
        ImageData::new(b"late".to_vec()),
    )])?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert!(!present(&app, "id:note-tab-3")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn open_pending_disk_read_switch_cancels_worker_and_drops_late_result() -> Result<(), String> {
    use crate::open_disk::{ReadStep, fixture_snapshot, start_disk_app, unique_dir};
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "disk.md", b"disk body");
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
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
    let mut app = parts.app;
    new_note(&mut app, false)?; // #1
    go_home(&mut app)?;
    app.on_pick_paths(vec![PathBuf::from(path)])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-reading", crate::open_disk::READING)?;
    assert!(parts.read.wait_calls(1, Duration::from_secs(5)));
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    assert!(!present(&app, "id:note-open-reading")?);
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait(Duration::from_millis(50))?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert!(!present(&app, "id:note-open-error")?);
    Ok(())
}

#[test]
fn save_pending_worker_and_checking_block_cycle_without_changing_active() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // #1
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    cycle_next(&mut app)?;
    cycle_prev(&mut app)?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert!(present(&app, "id:note-save-running")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    gate.release();
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;

    let gate = Gate::new();
    let (mut bound, _selected, existing) = crate::save_existing::start_bound_dirty_app(vec![
        crate::save_existing::ExistingStep::Blocked {
            gate: gate.clone(),
            outcome: ExistingFileCheckOutcome::Changed,
        },
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    go_home(&mut bound)?;
    new_note(&mut bound, true)?; // #2
    bound.press("id:note-tab-1")?;
    bound.wait_for("id:note-editor")?;
    bound.press("id:note-save")?;
    bound.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&bound, "id:note-save-running"), CHECKING_TEXT);
    cycle_next(&mut bound)?;
    cycle_prev(&mut bound)?;
    assert_eq!(view_text(&bound, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&bound, "id:note-save-running"), CHECKING_TEXT);
    assert_eq!(view_text(&bound, "id:note-tab-1"), "#1 Untitled MD •");
    gate.release();
    crate::save_existing::wait_save_error(&mut bound, crate::save_existing::BOUND_SAVE_CHANGED)?;
    cycle_next(&mut bound)?;
    wait_title(&mut bound, "Untitled MDX")?;
    Ok(())
}

const CHECKING_TEXT: &str = "Checking…";

#[test]
fn save_copy_pending_switch_cancels_worker_and_recovers_lease_without_late_write()
-> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_copy::fake_app(vec![
        PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    go_home(&mut app)?;
    new_note(&mut app, true)?; // #2 MDX
    paste(&mut app, "two")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    crate::save_copy::save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!present(&app, "id:note-save-copy-running")?);
    assert_eq!(editor_text(&app), "two");
    gate.release();
    app.wait(Duration::from_millis(80))?;
    assert_eq!(fake.call_count(), 1);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    crate::save_copy::save_to(&mut app, VALID_MDX_PATH)?;
    app.press("id:note-save-copy")?;
    crate::save_copy::wait_status(&mut app, crate::save_copy::SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);
    assert_eq!(fake.calls()[1].target, OsString::from(VALID_MDX_PATH));
    assert_eq!(fake.calls()[1].bytes, b"two");
    assert_eq!(editor_text(&app), "two");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}
