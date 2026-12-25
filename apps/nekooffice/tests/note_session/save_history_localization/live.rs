use super::*;
use std::time::Duration;

use crate::history_fixture::HistoryGate;
use nekooffice_localization::MessageId;
use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryProvenance, HistoryReadOutcome, HistoryReconcileOutcome,
    HistoryVersionId, HistoryVersionState,
};

fn assert_live_text(
    app: &mut Headless,
    tag: &Arc<Mutex<String>>,
    selector: &str,
    id: MessageId,
) -> Result<(), String> {
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(tag, app, locale)?;
        wait_text(app, selector, &localized(locale, id))?;
    }
    switch_locale(tag, app, "en")?;
    Ok(())
}

#[test]
fn panel_empty_button_and_labels_switch_live() -> Result<(), String> {
    let (_dir, path) = fixture("live-empty", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    assert_eq!(view_text(&app, "id:note-save-history"), "Save history…");
    assert_eq!(acc(&app, "id:note-save-history")?, "Save history…");
    open_history(&mut app)?;
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;
    assert_eq!(
        view_text(&app, "id:note-save-history-title"),
        "Save history"
    );
    assert_eq!(acc(&app, "id:note-save-history-panel")?, "Save history");
    assert_eq!(
        view_text(&app, "id:note-save-history-description"),
        "Versions saved before this file was overwritten. Restoring creates a new copy; it does not change the current file or this tab."
    );
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-history-title",
            &localized(locale, MessageId::NoteSaveHistoryTitle),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-description",
            &localized(locale, MessageId::NoteSaveHistoryDescription),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-empty",
            &localized(locale, MessageId::NoteSaveHistoryEmpty),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history",
            &localized(locale, MessageId::NoteSaveHistoryAction),
        )?;
        assert_eq!(
            acc(&app, "id:note-save-history")?,
            localized(locale, MessageId::NoteSaveHistoryAction)
        );
        assert_eq!(
            acc(&app, "id:note-save-history-panel")?,
            localized(locale, MessageId::NoteSaveHistoryTitle)
        );
    }
    let _ = assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-title",
        MessageId::NoteSaveHistoryTitle,
    );
    assert!(present(&app, "id:note-save-history-panel")?);
    Ok(())
}

#[test]
fn loading_and_unavailable_switch_live() -> Result<(), String> {
    let (_dir, path) = fixture("live-loading", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let gate: Arc<HistoryGate> = gate();
    history.block_next_list(gate.clone());
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-loading")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-loading",
        MessageId::NoteSaveHistoryLoading,
    )?;
    gate.release();
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;

    for (name, list, reconcile) in [
        (
            "live-list-unavailable",
            Some(HistoryListOutcome::Unavailable),
            None,
        ),
        ("live-list-stale", Some(HistoryListOutcome::StaleRoot), None),
        (
            "live-reconcile-stale",
            None,
            Some(HistoryReconcileOutcome::StaleRoot),
        ),
    ] {
        let (_dir, path) = fixture(name, b"body");
        let history = Arc::new(FakeHistory::default_success());
        if let Some(list) = list {
            history.push_list(list);
        }
        if let Some(reconcile) = reconcile {
            history.push_reconcile(reconcile);
        }
        let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
        open_history(&mut app)?;
        wait_text(
            &mut app,
            "id:note-save-history-unavailable",
            "Save history is unavailable for the current data folder. No file was changed.",
        )?;
        assert_live_text(
            &mut app,
            &tag,
            "id:note-save-history-unavailable",
            MessageId::NoteSaveHistoryUnavailable,
        )?;
    }
    Ok(())
}

#[test]
fn reconcile_loading_gate_switches_live() -> Result<(), String> {
    let (_dir, path) = fixture("live-reconcile-loading", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let gate: Arc<HistoryGate> = gate();
    history.block_next_reconcile(gate.clone());
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-loading")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-loading",
        MessageId::NoteSaveHistoryLoading,
    )?;
    gate.release();
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;
    Ok(())
}

#[test]
fn load_error_and_retry_paths_are_distinct() -> Result<(), String> {
    let (_dir, path) = fixture("live-retry-stale", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_list(HistoryListOutcome::Failed);
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history.clone(), &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    wait_text(
        &mut app,
        "id:note-save-history-error",
        "Save history could not be loaded. Try again.",
    )?;
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-retry",
        MessageId::NoteSaveHistoryRetry,
    )?;
    let list_before = history.list_calls();
    let reconcile_before = history.reconcile_calls();
    app.compose("id:note-editor", "ni")?;
    app.press("id:note-save-history-retry")?;
    wait_text(
        &mut app,
        "id:note-save-history-error",
        "The selected history version or document changed; no copy was created.",
    )?;
    assert_eq!(history.list_calls(), list_before);
    assert_eq!(history.reconcile_calls(), reconcile_before);
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-error",
        MessageId::NoteSaveHistoryRestoreStale,
    )?;
    app.compose("id:note-editor", "")?;

    let (_dir, path) = fixture("live-retry-load-failed", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_reconcile(HistoryReconcileOutcome::Failed);
    history.push_reconcile(HistoryReconcileOutcome::Failed);
    let mut app = start_mutable_history(&path, history.clone(), &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    wait_text(
        &mut app,
        "id:note-save-history-error",
        "Save history could not be loaded. Try again.",
    )?;
    assert_eq!(history.reconcile_calls(), 1);
    app.press("id:note-save-history-retry")?;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while history.reconcile_calls() < 2 {
        if std::time::Instant::now() >= deadline {
            return Err("retry did not issue a new reconcile request".to_owned());
        }
        app.next_change(Duration::from_millis(20))?;
    }
    wait_text(
        &mut app,
        "id:note-save-history-error",
        "Save history could not be loaded. Try again.",
    )?;
    assert_eq!(history.list_calls(), 0);
    Ok(())
}

#[test]
fn rows_confirm_two_press_and_cancel_switch_live() -> Result<(), String> {
    let (_dir, path) = fixture("live-rows", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let current = history_summary(
        24,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Unique,
    );
    let mut earlier = history_summary(
        9,
        HistoryProvenance::EarlierPathNeedConfirm,
        HistoryVersionState::Unreconciled,
    );
    earlier.sequence = 2;
    earlier.version_id =
        HistoryVersionId::new("00000000000000000002-00000000000000000000000000000000")
            .expect("version");
    history.push_list(HistoryListOutcome::Listed(vec![current, earlier]));
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.wait_for("id:note-save-history-row-1")?;
    assert_eq!(
        view_text(&app, "id:note-save-history-row-label-0"),
        "Version 1 · 24 bytes · 123 ms"
    );
    assert_eq!(
        view_text(&app, "id:note-save-history-row-label-1"),
        "Version 2 · 9 bytes · 123 ms"
    );
    assert_eq!(
        view_text(&app, "id:note-save-history-row-state-0"),
        "Protected"
    );
    assert_eq!(
        view_text(&app, "id:note-save-history-row-state-1"),
        "Unreconciled — kept for safety"
    );
    assert_eq!(
        view_text(&app, "id:note-save-history-row-provenance-0"),
        "Current document"
    );
    assert_eq!(
        view_text(&app, "id:note-save-history-row-provenance-1"),
        "Earlier path history — confirm before restoring"
    );
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-history-row-label-0",
            &localized_texts(
                locale,
                MessageId::NoteSaveHistoryVersionRow,
                &[
                    ("sequence", "1"),
                    ("bytes", "24"),
                    ("captured_at_ms", "123"),
                ],
            ),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-row-provenance-0",
            &localized(locale, MessageId::NoteSaveHistoryCurrentDocument),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-row-provenance-1",
            &localized(locale, MessageId::NoteSaveHistoryEarlierPath),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-row-state-1",
            &localized(locale, MessageId::NoteSaveHistoryUnreconciled),
        )?;
    }
    switch_locale(&tag, &mut app, "en")?;
    app.press("id:note-save-history-row-1")?;
    app.wait_for("id:note-save-history-restore")?;
    let requests_before = app.screen().file_requests().len();
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-confirm")?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(
        view_text(&app, "id:note-save-history-restore"),
        "Restore as copy anyway…"
    );
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-history-confirm",
            &localized(locale, MessageId::NoteSaveHistoryConfirm),
        )?;
        wait_text(
            &mut app,
            "id:note-save-history-restore",
            &localized(locale, MessageId::NoteSaveHistoryRestoreConfirm),
        )?;
    }
    switch_locale(&tag, &mut app, "en")?;
    app.on_pick_save_path(None)?;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        "Restore cancelled; no copy was created.",
    )?;
    assert!(app.screen().file_requests().len() > requests_before);
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-restore-error",
        MessageId::NoteSaveHistoryRestoreCancelled,
    )?;
    Ok(())
}

fn restore_read_error_is_live(
    name: &str,
    outcome: HistoryReadOutcome,
    id: MessageId,
) -> Result<(), String> {
    let (_dir, path) = fixture(name, b"body");
    let history = Arc::new(FakeHistory::default_success());
    let summary = history_summary(
        24,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Ordinary,
    );
    history.push_list(HistoryListOutcome::Listed(vec![summary]));
    history.push_read(outcome);
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press("id:note-save-history-row-0")?;
    app.on_pick_save_path(Some(path.with_file_name("restored-live.md")))?;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        &localized("en", id),
    )?;
    assert_live_text(&mut app, &tag, "id:note-save-history-restore-error", id)?;
    Ok(())
}

#[test]
fn restore_read_error_outcomes_are_reachable_and_live() -> Result<(), String> {
    for (name, outcome, id) in [
        (
            "live-create-failed",
            HistoryReadOutcome::Failed,
            MessageId::NoteSaveHistoryRestoreCreateFailed,
        ),
        (
            "live-integrity",
            HistoryReadOutcome::IntegrityFailed,
            MessageId::NoteSaveHistoryRestoreIntegrity,
        ),
        (
            "live-stale",
            HistoryReadOutcome::StaleRoot,
            MessageId::NoteSaveHistoryRestoreStale,
        ),
        (
            "live-expired",
            HistoryReadOutcome::NotFound,
            MessageId::NoteSaveHistoryRestoreExpired,
        ),
        (
            "live-too-large",
            HistoryReadOutcome::TooLarge,
            MessageId::NoteSaveHistoryRestoreTooLarge,
        ),
    ] {
        restore_read_error_is_live(name, outcome, id)?;
    }
    Ok(())
}

fn restore_chooser_failure_is_live(
    name: &str,
    pick: Option<std::path::PathBuf>,
    expects_read: bool,
    id: MessageId,
) -> Result<(), String> {
    let (dir, path) = fixture(name, b"body");
    let history = Arc::new(FakeHistory::default_success());
    let summary = history_summary(
        24,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Ordinary,
    );
    history.push_list(HistoryListOutcome::Listed(vec![summary.clone()]));
    if expects_read {
        history.push_read(history_read(&summary, b"restored"));
    }
    let answer = if pick.is_some() { pick } else { None };
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press("id:note-save-history-row-0")?;
    if let Some(answer) = answer {
        app.on_pick_save_path(Some(answer))?;
    } else {
        app.set_environment("save-dialog-disabled", |environment| {
            environment.file_requests = false;
        })?;
    }
    let _ = dir;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        &localized("en", id),
    )?;
    assert_live_text(&mut app, &tag, "id:note-save-history-restore-error", id)?;
    Ok(())
}

#[test]
fn restore_chooser_errors_are_reachable_and_live() -> Result<(), String> {
    restore_chooser_failure_is_live(
        "live-dialog-failed",
        None,
        false,
        MessageId::NoteSaveHistoryRestoreDialogFailed,
    )?;
    let (_dir, path) = fixture("live-extension", b"body");
    restore_chooser_failure_is_live(
        "live-extension",
        Some(path.with_extension("txt")),
        false,
        MessageId::NoteSaveHistoryRestoreExtension,
    )?;
    restore_chooser_failure_is_live(
        "live-path-invalid",
        Some(std::path::PathBuf::from("relative.md")),
        false,
        MessageId::NoteSaveHistoryRestorePathInvalid,
    )?;
    let (dir, _path) = fixture("live-target-exists", b"body");
    let occupied = dir.join("occupied.md");
    std::fs::write(&occupied, b"occupied").expect("occupied");
    restore_chooser_failure_is_live(
        "live-target-exists",
        Some(occupied),
        true,
        MessageId::NoteSaveHistoryRestoreTargetExists,
    )?;
    Ok(())
}

#[test]
fn restore_pending_success_and_focus_switch_live() -> Result<(), String> {
    let (dir, path) = fixture("live-success", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let summary = history_summary(
        6,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Ordinary,
    );
    history.push_list(HistoryListOutcome::Listed(vec![summary.clone()]));
    history.push_read(history_read(&summary, b"restored"));
    let gate: Arc<HistoryGate> = gate();
    history.block_next_read(gate.clone());
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press("id:note-save-history-row-0")?;
    let copy = dir.join("restored-live.md");
    app.on_pick_save_path(Some(copy.clone()))?;
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-restore-pending")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_live_text(
        &mut app,
        &tag,
        "id:note-save-history-restore-pending",
        MessageId::NoteSaveHistoryRestoring,
    )?;
    assert!(!app.screen().enabled("id:note-save-history-close")?);
    gate.release();
    wait_text(
        &mut app,
        "id:bootstrap-status",
        "History version restored as a new copy and opened in a new tab.",
    )?;
    app.wait_for("id:note-tab-2")?;
    assert!(!present(&app, "id:note-save-history-panel")?);
    assert!(!present(&app, "id:note-save-history-status")?);
    assert_eq!(std::fs::read(&copy).expect("copy"), b"restored");
    assert_eq!(std::fs::read(&path).expect("original"), b"body");
    Ok(())
}

#[test]
fn panel_close_and_error_clear_switch_live() -> Result<(), String> {
    let (_dir, path) = fixture("live-clear", b"body");
    let history = Arc::new(FakeHistory::default_success());
    history.push_list(HistoryListOutcome::Failed);
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(&path, history, &tag, &calls, 960.0, None)?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-error")?;
    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:note-save-history-error",
        &localized("zh-CN", MessageId::NoteSaveHistoryLoadFailed),
    )?;
    app.press("id:note-save-history-close")?;
    app.wait_for_gone("id:note-save-history-panel", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-save-history-error")?);
    Ok(())
}
