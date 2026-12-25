use super::copy_support::*;
use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use std::sync::Arc;

const EXISTS: &str = "The selected file already exists; nothing was overwritten.";
const NOT_CREATED: &str = "The copy could not be written; no new file was created.";
const CANCELLED: &str = "Save copy cancelled; no file was written.";
const UNKNOWN: &str = "The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying. This tab was not changed.";
const NOT_STARTED: &str = "The copy could not be started; no file was written.";

#[test]
fn all_port_outcomes_map_exactly_without_touching_source() -> Result<(), String> {
    for (outcome, expected) in [
        // Cancelled is reachable only from a scripted or port-internal result;
        // the worker CancelFlag is never cancelled and there is no cancel UI.
        (SelectedFileWriteOutcome::Cancelled, CANCELLED),
        (SelectedFileWriteOutcome::TargetExists, EXISTS),
        (SelectedFileWriteOutcome::TargetConflict, NOT_CREATED),
        (SelectedFileWriteOutcome::Failed, NOT_CREATED),
        (SelectedFileWriteOutcome::ParentMissing, NOT_CREATED),
        (SelectedFileWriteOutcome::ParentNotDirectory, NOT_CREATED),
        (SelectedFileWriteOutcome::UnsafePath, NOT_CREATED),
        (SelectedFileWriteOutcome::PermissionDenied, NOT_CREATED),
        (SelectedFileWriteOutcome::Unsupported, NOT_CREATED),
        (SelectedFileWriteOutcome::Unavailable, NOT_CREATED),
    ] {
        let fake = ScriptedSavePort::new(vec![PortStep::Immediate(not_created(outcome))]);
        let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
        new_tex(&mut app)?;
        paste(&mut app, "body")?;
        copy_to(&mut app, &unused_path())?;
        app.press("id:tex-save-copy")?;
        wait_copy_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 1, "{outcome:?}");
        assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
        assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
        assert!(present(&app, "id:tex-source-badge")?);
        assert!(enabled(&app, "id:tex-save")?);
        assert!(enabled(&app, "id:tex-save-copy")?);
    }
    Ok(())
}

#[test]
fn unconfirmed_and_panic_report_unknown_without_reconcile_or_close_lock() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![
        PortStep::Immediate(not_created(SelectedFileWriteOutcome::Unconfirmed)),
        PortStep::Immediate(created()),
    ]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "draft")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_error(&mut app, UNKNOWN)?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(enabled(&app, "id:tex-save")?);
    assert_eq!(fake.call_count(), 1);

    // Copy does not enter reconciling: closing a dirty tab uses the normal prompt.
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-close-save-copy")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:tex-editor")?);

    let panic_fake = ScriptedSavePort::new(vec![PortStep::Panic, PortStep::Immediate(created())]);
    let mut panic = start_english_with_copy_port(Arc::new(panic_fake.clone()), None)?;
    new_tex(&mut panic)?;
    copy_to(&mut panic, &unused_path())?;
    panic.press("id:tex-save-copy")?;
    wait_copy_error(&mut panic, UNKNOWN)?;
    assert_eq!(panic_fake.call_count(), 1);
    assert!(enabled(&panic, "id:tex-save-copy")?);
    panic.press("id:tex-save-copy")?;
    wait_copy_status(
        &mut panic,
        "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.",
    )?;
    assert_eq!(panic_fake.call_count(), 2, "panic must release the lease");
    Ok(())
}

#[test]
fn ime_pending_disables_copy_and_never_opens_dialog() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    app.compose("id:tex-editor", "ni")?;
    assert!(!enabled(&app, "id:tex-save-copy")?);
    let requests = app.screen().file_requests().len();
    let _ = app.press("id:tex-save-copy");
    assert_eq!(fake.call_count(), 0);
    assert_eq!(app.screen().file_requests().len(), requests);
    app.compose("id:tex-editor", "")?;
    assert!(enabled(&app, "id:tex-save-copy")?);
    Ok(())
}

#[test]
fn ticket_exhaustion_is_fail_closed_before_dialog_and_port() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), Some(u64::MAX))?;
    new_tex(&mut app)?;
    app.press("id:tex-save-copy")?;
    wait_copy_error(&mut app, NOT_STARTED)?;
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    assert_eq!(text(&app, "id:tex-save-copy"), "Save a copy…");
    assert!(enabled(&app, "id:tex-save-copy")?);

    let edge_fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut edge = start_english_with_copy_port(Arc::new(edge_fake.clone()), Some(u64::MAX - 1))?;
    new_tex(&mut edge)?;
    copy_to(&mut edge, &unused_path())?;
    edge.press("id:tex-save-copy")?;
    wait_copy_status(
        &mut edge,
        "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.",
    )?;
    assert_eq!(edge_fake.call_count(), 1);
    edge.press("id:tex-save-copy")?;
    wait_copy_error(&mut edge, NOT_STARTED)?;
    assert_eq!(edge_fake.call_count(), 1);
    assert_eq!(edge.screen().file_requests().len(), 1);
    Ok(())
}

#[test]
fn reconciling_tex_tab_disables_copy_with_zero_dialog_or_port() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(not_created(
        SelectedFileWriteOutcome::Unconfirmed,
    ))]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    app.on_pick_save_path(Some(std::path::PathBuf::from("/tmp/reconciling.tex")))?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-error")?;
    assert!(!enabled(&app, "id:tex-save-copy")?);
    let requests = app.screen().file_requests().len();
    let _ = app.press("id:tex-save-copy");
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    assert!(!present(&app, "id:tex-save-copy-pending")?);
    assert!(!present(&app, "id:tex-save-copy-error")?);
    Ok(())
}
