use std::sync::Arc;

use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryProvenance, HistoryVersionSummary,
};

use crate::history_fixture::{FakeHistory, HistoryGate};
use crate::{editor_text, present, view_text, wait_text};

use super::{fixture_file, read_for, start_history_app, summary_for};

const RESTORE_SUCCESS: &str = "History version restored as a new copy and opened in a new tab.";
const RESTORE_CANCELLED: &str = "Restore cancelled; no copy was created.";
const RESTORE_EXPIRED: &str = "This history version is no longer available; reopen Save history.";
const RESTORE_TOO_LARGE: &str =
    "This history version is larger than the current 8 MB copy limit and was not restored.";
const RESTORE_CLOSE_BLOCKED: &str =
    "Close cannot complete while a history restore is in progress; wait for it to finish.";

fn open_history_list(
    app: &mut nsh_testing::Headless,
    history: &FakeHistory,
    summary: HistoryVersionSummary,
    bytes: &[u8],
) -> Result<(), String> {
    history.push_list(HistoryListOutcome::Listed(vec![summary.clone()]));
    history.push_read(read_for(&summary, bytes));
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press("id:note-save-history-row-0")?;
    Ok(())
}

#[test]
fn restore_success_opens_new_bound_tab_with_readback_baseline() -> Result<(), String> {
    let (dir, path) = fixture_file("restore-success", b"original body");
    let history = Arc::new(FakeHistory::default_success());
    let body = b"restored body";
    let summary = summary_for(body.len() as u64, HistoryProvenance::CurrentDocument);
    let mut app = start_history_app(&path, history.clone())?;
    open_history_list(&mut app, &history, summary, body)?;
    let copy_path = dir.join("restored.md");
    app.on_pick_save_path(Some(copy_path.clone()))?;
    app.press("id:note-save-history-restore")?;
    wait_text(&mut app, "id:bootstrap-status", RESTORE_SUCCESS)?;
    app.wait_for("id:note-tab-2")?;
    assert_eq!(editor_text(&app), "restored body");
    assert_eq!(std::fs::read(&copy_path).expect("copy"), body);
    assert_eq!(std::fs::read(&path).expect("original"), b"original body");
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert!(!present(&app, "id:note-save-history-panel")?);
    assert!(app.screen().enabled("id:note-save-history")?);
    // Success focus moved to the new tab (not the editor): typing does not
    // insert into the restored body.
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "restored body");
    Ok(())
}

#[test]
fn restore_too_large_is_rejected_before_chooser() -> Result<(), String> {
    let (_dir, path) = fixture_file("restore-large", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let summary = summary_for(8_388_609, HistoryProvenance::CurrentDocument);
    let mut app = start_history_app(&path, history.clone())?;
    open_history_list(&mut app, &history, summary, b"not reached")?;
    let before = app.screen().file_requests().len();
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        RESTORE_TOO_LARGE,
    )?;
    assert_eq!(app.screen().file_requests().len(), before);
    assert_eq!(history.read_calls(), 0);
    Ok(())
}

#[test]
fn restore_chooser_holds_lease_and_blocks_save_copy_close_and_navigation() -> Result<(), String> {
    let (dir, path) = fixture_file("restore-gate", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let body = b"restored body";
    let summary = summary_for(body.len() as u64, HistoryProvenance::CurrentDocument);
    let gate = HistoryGate::new();
    history.block_next_read(gate.clone());
    let mut app = start_history_app(&path, history.clone())?;
    open_history_list(&mut app, &history, summary, body)?;
    let copy_path = dir.join("restore-gated.md");
    app.on_pick_save_path(Some(copy_path))?;
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-restore-pending")?;
    assert!(
        app.screen()
            .file_requests()
            .iter()
            .any(|request| matches!(request, nsh_core::file_dialog::FileRequest::SaveDialog(_)))
    );
    app.wait_for("id:note-save-history-restore-pending")?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    app.press_key("escape")?;
    assert!(present(&app, "id:note-save-history-restore-pending")?);
    assert!(!app.screen().enabled("id:note-save")?);
    assert!(!app.screen().enabled("id:note-save-copy")?);
    assert!(!app.screen().enabled("id:note-save-history-close")?);
    app.press_key("mod+shift+p")?;
    assert!(!present(&app, "id:command-palette")?);
    app.press_key("mod+k")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    let _ = app.press("id:command-home");
    assert!(!present(&app, "id:page-home")?);
    assert!(!present(&app, "id:note-home-open-file")?);
    assert!(!present(&app, "id:note-home-open-disk-file")?);
    assert!(!present(&app, "id:note-save-status")?);
    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", RESTORE_CLOSE_BLOCKED)?;
    let _ = app.press("id:note-save-copy");
    assert_eq!(history.read_calls(), 1);
    gate.release();
    wait_text(&mut app, "id:bootstrap-status", RESTORE_SUCCESS)?;
    app.wait_for_gone(
        "id:note-save-history-restore-pending",
        std::time::Duration::from_secs(2),
    )?;
    assert!(!present(&app, "id:note-close-blocked")?);
    Ok(())
}

#[test]
fn restore_chooser_cancel_releases_lease_with_zero_writes() -> Result<(), String> {
    let (_dir, path) = fixture_file("restore-cancel", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let body = b"restored body";
    let summary = summary_for(body.len() as u64, HistoryProvenance::CurrentDocument);
    let mut app = start_history_app(&path, history.clone())?;
    open_history_list(&mut app, &history, summary, body)?;
    app.on_pick_save_path(None)?;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        RESTORE_CANCELLED,
    )?;
    app.wait_for_gone(
        "id:note-save-history-restore-pending",
        std::time::Duration::from_secs(2),
    )?;
    assert!(app.screen().enabled("id:note-save-copy")?);
    assert!(!present(&app, "id:note-close-blocked")?);
    assert_eq!(history.read_calls(), 0);
    assert_eq!(std::fs::read(&path).expect("original"), b"body");
    Ok(())
}

#[test]
fn not_created_failure_focuses_primary_button_observably() -> Result<(), String> {
    let (dir, path) = fixture_file("restore-focus-target-exists", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let body = b"restored body";
    let summary = summary_for(body.len() as u64, HistoryProvenance::CurrentDocument);
    let mut app = start_history_app(&path, history.clone())?;
    open_history_list(&mut app, &history, summary, body)?;
    let existing = dir.join("exists.md");
    std::fs::write(&existing, b"occupied").expect("existing");
    app.on_pick_save_path(Some(existing))?;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        "A file already exists at that location. Choose a new name; nothing was overwritten.",
    )?;
    let requests = app.screen().file_requests().len();
    // Error focuses the primary restore button; Space starts another restore
    // attempt (the single scripted read is exhausted, proving a new attempt).
    app.press_key("space")?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let expired = view_text(&app, "id:note-save-history-restore-error") == RESTORE_EXPIRED;
        let requested = app.screen().file_requests().len() > requests;
        if expired || requested {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "primary focus did not start a new restore: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
    if present(&app, "id:note-save-history-restore-pending")? {
        app.on_pick_save_path(None)?;
    }
    Ok(())
}
