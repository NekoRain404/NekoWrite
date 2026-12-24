use std::sync::Arc;

use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryProvenance, HistoryReconcileOutcome,
};

use crate::history_fixture::FakeHistory;
use crate::{present, view_text, wait_text};
use nsh_testing::Headless;

use super::{fixture_file, start_history_app, summary_for};

#[test]
fn empty_panel_closes_without_writes() -> Result<(), String> {
    let (_dir, path) = fixture_file("empty", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let mut app = start_history_app(&path, history.clone())?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-panel")?;
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;
    app.press("id:note-save-history-close")?;
    app.wait_for_gone(
        "id:note-save-history-panel",
        std::time::Duration::from_secs(2),
    )?;
    assert!(history.list_calls() >= 1);
    assert_eq!(std::fs::read(&path).expect("file"), b"body");
    Ok(())
}

#[test]
fn reconcile_or_list_failure_never_shows_empty_state() -> Result<(), String> {
    let (_dir, path) = fixture_file("failure", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_reconcile(HistoryReconcileOutcome::Failed);
    let mut app = start_history_app(&path, history.clone())?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-error")?;
    assert!(!present(&app, "id:note-save-history-empty")?);
    assert_eq!(history.list_calls(), 0);

    let history = Arc::new(FakeHistory::default_success());
    history.push_list(HistoryListOutcome::Unavailable);
    let (_dir2, path2) = fixture_file("failure-list", b"body");
    let mut app = start_history_app(&path2, history)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-unavailable")?;
    assert!(!present(&app, "id:note-save-history-empty")?);
    Ok(())
}

#[test]
fn earlier_path_history_requires_explicit_confirmation_before_chooser() -> Result<(), String> {
    let (_dir, path) = fixture_file("earlier", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_list(HistoryListOutcome::Listed(vec![summary_for(
        4,
        HistoryProvenance::EarlierPathNeedConfirm,
    )]));
    let mut app = start_history_app(&path, history.clone())?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    wait_text(
        &mut app,
        "id:note-save-history-row-provenance-0",
        "Earlier path history — confirm before restoring",
    )?;
    app.press("id:note-save-history-row-0")?;
    let requests = app.screen().file_requests().len();
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-confirm")?;
    assert_eq!(app.screen().file_requests().len(), requests);
    assert_eq!(history.read_calls(), 0);
    assert!(app.screen().enabled("id:note-save-history-restore")?);
    Ok(())
}

#[test]
fn current_document_panel_is_independent_of_active_tab_switch() -> Result<(), String> {
    let (_dir, path) = fixture_file("independent", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_list(HistoryListOutcome::Listed(vec![summary_for(
        4,
        HistoryProvenance::CurrentDocument,
    )]));
    let mut app = start_history_app(&path, history)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press_key("mod+n")?;
    app.wait_for("id:note-editor")?;
    assert!(present(&app, "id:note-save-history-panel")?);
    wire_panel_visible(&app)?;
    Ok(())
}

fn wire_panel_visible(app: &Headless) -> Result<(), String> {
    if view_text(app, "id:note-save-history-title") != "Save history" {
        return Err("history panel did not remain bound".to_owned());
    }
    Ok(())
}

#[test]
fn esc_closes_returns_button_focus_and_overlay_esc_closes_first() -> Result<(), String> {
    let (_dir, path) = fixture_file("focus-esc", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let mut app = start_history_app(&path, history)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-panel")?;
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;
    app.press_key("escape")?;
    app.wait_for_gone(
        "id:note-save-history-panel",
        std::time::Duration::from_secs(2),
    )?;
    // Observable focus return: Space activates the focused history button.
    app.press_key("space")?;
    app.wait_for("id:note-save-history-panel")?;
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;
    // Opening focused the Close button; Space closes the panel.
    app.press_key("space")?;
    app.wait_for_gone(
        "id:note-save-history-panel",
        std::time::Duration::from_secs(2),
    )?;
    // Overlay precedence: Esc closes palette first, then the panel.
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-panel")?;
    app.press_key("mod+shift+p")?;
    app.wait_for("id:command-palette")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:command-palette", std::time::Duration::from_secs(2))?;
    assert!(present(&app, "id:note-save-history-panel")?);
    app.press_key("escape")?;
    app.wait_for_gone(
        "id:note-save-history-panel",
        std::time::Duration::from_secs(2),
    )?;
    Ok(())
}
