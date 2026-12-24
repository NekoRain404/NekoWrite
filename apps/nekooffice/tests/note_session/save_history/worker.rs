use std::sync::Arc;

use nekooffice_platform::ExistingFileCheckOutcome as Outcome;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome as ReplaceOutcome;
use nekooffice_platform::save_history::{HistoryCaptureOutcome, HistoryConfirmOutcome};

use crate::history_fixture::FakeHistory;
use crate::save_existing::{
    BOUND_DIRTY, ExistingStep, REPLACE_CHANGED, REPLACE_SAVED, REPLACE_UNKNOWN, ReplaceStep,
    fresh_baseline, start_bound_dirty_app_with_history, wait_save_error, wait_save_status,
};

fn staged_baseline() -> nekooffice_platform::CreatedFileBaseline {
    fresh_baseline("history-worker")
}

const HISTORY_PENDING_WARNING: &str = "The file was replaced, but the previous version could not be confirmed in history yet. It is retained for reconciliation and is not shown as a confirmed backup.";
const PRUNE_DEFERRED_WARNING: &str = "The file was replaced and the history version was confirmed, but older history versions could not be pruned yet. They are still retained.";
const HISTORY_TOO_LARGE: &str = "The previous version is larger than the 20 MB history limit, so the file was not overwritten. No history version was saved.";

#[test]
fn replaced_confirm_failure_is_warning_not_save_failure() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    history.push_confirm(HistoryConfirmOutcome::PendingReconcile);
    let (mut app, _selected, _existing, replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Replaced {
            baseline: staged_baseline(),
        })],
        history.clone(),
    )?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    crate::wait_text(
        &mut app,
        "id:note-save-history-warning",
        HISTORY_PENDING_WARNING,
    )?;
    assert!(!crate::present(&app, "id:note-save-error")?);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(history.confirm_calls(), 1);
    Ok(())
}

#[test]
fn prune_deferred_is_independent_warning() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    history.push_confirm(HistoryConfirmOutcome::CommittedPruneDeferred);
    let (mut app, _selected, _existing, _replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Replaced {
            baseline: staged_baseline(),
        })],
        history.clone(),
    )?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    crate::wait_text(
        &mut app,
        "id:note-save-history-warning",
        PRUNE_DEFERRED_WARNING,
    )?;
    assert_eq!(history.confirm_calls(), 1);
    Ok(())
}

#[test]
fn unknown_keeps_pending_without_confirm_or_discard_or_saved_claim() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    let (mut app, _selected, _existing, replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Unknown)],
        history.clone(),
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_UNKNOWN)?;
    assert_eq!(replace.call_count(), 1);
    assert_eq!(history.capture_calls(), 1);
    assert_eq!(history.confirm_calls(), 0);
    assert_eq!(history.discard_calls(), 0);
    assert_eq!(
        crate::view_text(&app, "id:note-dirty-status"),
        crate::save_existing::RECONCILING
    );
    assert!(!crate::present(&app, "id:note-save-status")?);
    Ok(())
}

#[test]
fn pre_publish_failure_discards_only_this_pending() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    let (mut app, _selected, _existing, replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Changed)],
        history.clone(),
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert_eq!(replace.call_count(), 1);
    assert_eq!(history.capture_calls(), 1);
    assert_eq!(history.discard_calls(), 1);
    assert_eq!(history.confirm_calls(), 0);
    assert_eq!(crate::view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    Ok(())
}

#[test]
fn history_too_large_refuses_before_replace() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    history.push_capture(HistoryCaptureOutcome::TooLarge);
    let (mut app, _selected, _existing, replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Replaced {
            baseline: staged_baseline(),
        })],
        history,
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, HISTORY_TOO_LARGE)?;
    assert_eq!(replace.call_count(), 0);
    assert_eq!(crate::view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    Ok(())
}

#[test]
fn empty_old_file_continues_replace_without_confirm() -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    history.push_capture(HistoryCaptureOutcome::Empty);
    let (mut app, _selected, _existing, replace) = start_bound_dirty_app_with_history(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Replaced {
            baseline: staged_baseline(),
        })],
        history.clone(),
    )?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    assert_eq!(replace.call_count(), 1);
    assert_eq!(history.confirm_calls(), 0);
    assert!(!crate::present(&app, "id:note-save-history-warning")?);
    Ok(())
}
