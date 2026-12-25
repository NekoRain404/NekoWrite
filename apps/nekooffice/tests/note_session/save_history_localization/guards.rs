use super::*;
use std::time::Duration;

use crate::save_localization::{open_dirty_prompt, paste, start_mutable};
use nekooffice_localization::MessageId;
use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryProvenance, HistoryVersionState,
};

#[test]
fn home_has_no_history_button_and_ime_prompt_modal_disable_it() -> Result<(), String> {
    let (tag, calls) = locale_handle();
    let (home, _) = start_mutable(&tag, &calls, Vec::new())?;
    assert!(!present(&home, "id:note-save-history")?);

    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    paste(&mut app, "base")?;
    app.compose("id:note-editor", "ni")?;
    assert!(!app.screen().enabled("id:note-save-history")?);
    assert!(!present(&app, "id:note-save-history-panel")?);
    app.compose("id:note-editor", "")?;

    let (mut prompt, _) = start_mutable(&tag, &calls, Vec::new())?;
    open_dirty_prompt(&mut prompt, "draft")?;
    assert!(!prompt.screen().enabled("id:note-save-history")?);
    assert!(!present(&prompt, "id:note-save-history-panel")?);

    let (mut modal, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut modal, false)?;
    modal.press_key("mod+shift+p")?;
    modal.wait_for("id:command-palette")?;
    assert!(!modal.screen().enabled("id:note-save-history")?);
    modal.press_key("escape")?;
    modal.wait_for_gone("id:command-palette", Duration::from_secs(2))?;
    modal.press_key("mod+k")?;
    modal.wait_for("id:note-search-overlay")?;
    assert!(!modal.screen().enabled("id:note-save-history")?);
    assert!(!present(&modal, "id:note-save-history-panel")?);
    Ok(())
}

#[test]
fn panel_open_ticket_exhaustion_uses_max_minus_one() -> Result<(), String> {
    let (_dir, path) = fixture("guard-ticket-panel", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(
        &path,
        history.clone(),
        &tag,
        &calls,
        960.0,
        Some(u64::MAX - 1),
    )?;
    open_history(&mut app)?;
    wait_text(
        &mut app,
        "id:note-save-history-error",
        "Could not start history operation because the in-memory ticket is exhausted.",
    )?;
    assert_eq!(history.reconcile_calls(), 0);
    assert_eq!(history.list_calls(), 0);
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-history-error",
            &localized(locale, MessageId::NoteSaveHistoryTicketExhausted),
        )?;
    }
    assert!(present(&app, "id:note-save-history-retry")?);
    Ok(())
}

#[test]
fn restore_ticket_exhaustion_uses_max_minus_two() -> Result<(), String> {
    let (_dir, path) = fixture("guard-ticket-restore", b"body");
    let history = Arc::new(FakeHistory::default_success());
    let summary = history_summary(
        24,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Ordinary,
    );
    history.push_list(HistoryListOutcome::Listed(vec![summary]));
    let (tag, calls) = locale_handle();
    let mut app = start_mutable_history(
        &path,
        history.clone(),
        &tag,
        &calls,
        960.0,
        Some(u64::MAX - 2),
    )?;
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.press("id:note-save-history-row-0")?;
    let requests = app.screen().file_requests().len();
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:note-save-history-restore-error",
        "Could not start history operation because the in-memory ticket is exhausted.",
    )?;
    assert_eq!(app.screen().file_requests().len(), requests);
    assert_eq!(history.read_calls(), 0);
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-history-restore-error",
            &localized(locale, MessageId::NoteSaveHistoryTicketExhausted),
        )?;
    }
    Ok(())
}

#[test]
fn restore_pending_blocks_close_with_existing_copy_and_locale() -> Result<(), String> {
    let (_dir, path) = fixture("guard-close-block", b"body");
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
    app.on_pick_save_path(Some(path.with_file_name("guard-copy.md")))?;
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-restore-pending")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:note-tab-close-1")?;
    wait_text(
        &mut app,
        "id:note-close-blocked",
        "Close cannot complete while a history restore is in progress; wait for it to finish.",
    )?;
    for locale in ["zh-CN", "ja", "es"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-close-blocked",
            &localized(locale, MessageId::NoteCloseBlockedRestore),
        )?;
    }
    assert!(!app.screen().enabled("id:note-save-history-close")?);
    gate.release();
    wait_text(
        &mut app,
        "id:bootstrap-status",
        "History version restored as a new copy and opened in a new tab.",
    )?;
    Ok(())
}
