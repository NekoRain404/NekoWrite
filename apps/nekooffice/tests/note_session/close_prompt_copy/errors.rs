use super::*;
use nekooffice_platform::{SelectedFilePort, SelectedFileWriteOutcome};

const PATH_INVALID: &str = "The selected path cannot be used as a new file; no file was written.";
const EXTENSION: &str = "The selected file name must end in .md or .mdx; no file was written.";
const DIALOG_ERROR: &str = "The save dialog is unavailable; no file was written.";
const TARGET_EXISTS: &str = "The selected file already exists; nothing was overwritten.";
const TARGET_CONFLICT: &str =
    "The selected path could not be safely used as a new file; nothing was overwritten or written.";
const CANCELLED_PREPUBLISH: &str =
    "Saving the copy was cancelled before the file was published; no new file was created.";
const NOT_PUBLISHED: &str = "The copy could not be written; no new file was created.";
const UNCONFIRMED: &str = "The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying.";
const PARENT_MISSING: &str = "The selected file's folder no longer exists; no file was written.";
const PARENT_NOT_DIRECTORY: &str =
    "The selected file's parent is not a directory; no file was written.";
const SYMLINK: &str = "The selected path is a symlink or contains a symlink; it was not followed and no file was written.";
const PERMISSION: &str =
    "The selected folder could not be written: permission denied; no file was written.";
const UNSUPPORTED: &str = "The required safe create-only open is not supported here; no fallback was attempted and no file was written.";
const OS_ERROR: &str =
    "The copy could not be written because of an operating-system error; no file was created.";
const TOO_LARGE: &str = "The note is larger than the 8 MiB copy limit; no file was written.";
const TICKET_EXHAUSTED: &str =
    "Could not start saving a copy because the in-memory ticket is exhausted; no file was written.";
const WORKER_PANIC: &str =
    "The copy worker stopped unexpectedly. The selected file may or may not exist; check the path.";
const BUSY: &str = "Another copy operation is still finishing; no file was written.";

#[test]
fn prompt_dialog_cancel_and_unavailable_use_prompt_selector_with_zero_writes() -> Result<(), String>
{
    let (mut cancel, cancel_fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut cancel, "draft")?;
    cancel.on_pick_save_path(None)?;
    cancel.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut cancel, CANCEL_STATUS)?;
    assert_eq!(cancel_fake.call_count(), 0);
    assert!(present(&cancel, "id:note-close-prompt")?);
    assert_eq!(view_text(&cancel, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&cancel, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&cancel, "id:note-tab-1"), "#1 Untitled MD •");

    let (mut failed, failed_fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut failed, "draft")?;
    failed.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut failed, DIALOG_ERROR)?;
    assert_eq!(failed_fake.call_count(), 0);
    assert!(failed.screen().file_requests().is_empty());
    assert!(present(&failed, "id:note-close-prompt")?);
    assert_eq!(
        view_text(&failed, "id:note-close-prompt-title"),
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes."
    );
    Ok(())
}

#[test]
fn prompt_invalid_paths_and_extensions_fail_before_any_worker() -> Result<(), String> {
    let (mut app, fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut app, "draft")?;
    for (path, expected) in [
        ("relative.md", PATH_INVALID),
        ("/", PATH_INVALID),
        ("/tmp/dir/", PATH_INVALID),
        ("/tmp/./a.md", PATH_INVALID),
        ("/tmp/a.txt", EXTENSION),
        ("/tmp/no-extension", EXTENSION),
    ] {
        save_to(&mut app, path)?;
        app.press("id:note-close-save-copy")?;
        wait_prompt_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 0, "path {path:?}");
        assert!(present(&app, "id:note-close-prompt")?);
        assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
        assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    }
    Ok(())
}

#[test]
fn prompt_worker_outcomes_map_to_exact_messages_without_touching_prompt_or_tab()
-> Result<(), String> {
    for (outcome, expected) in [
        (SelectedFileWriteOutcome::Cancelled, CANCELLED_PREPUBLISH),
        (SelectedFileWriteOutcome::TargetExists, TARGET_EXISTS),
        (SelectedFileWriteOutcome::TargetConflict, TARGET_CONFLICT),
        (SelectedFileWriteOutcome::Failed, NOT_PUBLISHED),
        (SelectedFileWriteOutcome::Unconfirmed, UNCONFIRMED),
        (SelectedFileWriteOutcome::ParentMissing, PARENT_MISSING),
        (
            SelectedFileWriteOutcome::ParentNotDirectory,
            PARENT_NOT_DIRECTORY,
        ),
        (SelectedFileWriteOutcome::UnsafePath, SYMLINK),
        (SelectedFileWriteOutcome::PermissionDenied, PERMISSION),
        (SelectedFileWriteOutcome::Unsupported, UNSUPPORTED),
        (SelectedFileWriteOutcome::Unavailable, OS_ERROR),
    ] {
        let (mut app, fake) = fake_app(vec![PortStep::Immediate(outcome)])?;
        pressed_prompt(&mut app, "content")?;
        let title = view_text(&app, "id:note-close-prompt");
        save_to(&mut app, VALID_PATH)?;
        app.press("id:note-close-save-copy")?;
        wait_prompt_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 1, "outcome {outcome:?}");
        assert!(present(&app, "id:note-close-prompt")?);
        assert_eq!(view_text(&app, "id:note-close-prompt"), title);
        assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
        assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
        assert_eq!(fake.calls()[0].bytes, b"content");
    }
    assert!(!UNCONFIRMED.contains("no file"));
    Ok(())
}

#[test]
fn prompt_worker_panic_reports_unknown_and_releases_the_copy_lease() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![
        PortStep::Panic,
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    pressed_prompt(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut app, WORKER_PANIC)?;
    assert!(!WORKER_PANIC.contains("no file"));
    assert_eq!(fake.call_count(), 1);
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert_eq!(fake.call_count(), 2, "panic must release the worker lease");
    assert!(present(&app, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn prompt_ticket_exhaustion_is_fail_closed_with_zero_dialog_and_zero_worker() -> Result<(), String>
{
    let fake = FakePort::new(Vec::new());
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let mut app = start_save_app(port, Some(u64::MAX), None)?;
    pressed_prompt(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut app, TICKET_EXHAUSTED)?;
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    assert!(!present(&app, "id:note-close-save-copy-pending")?);
    assert!(!present(&app, "id:note-close-save-copy-running")?);
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn prompt_busy_when_previous_copy_worker_still_holds_the_lease() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![
        PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    let requests = app.screen().file_requests().len();
    app.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut app, BUSY)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    assert!(present(&app, "id:note-close-prompt")?);

    gate.release();
    app.settle();
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn prompt_note_over_eight_mib_fails_before_worker() -> Result<(), String> {
    let (mut app, fake) = fake_app(Vec::new())?;
    new_note(&mut app, false)?;
    let huge = "a".repeat(8_388_609);
    paste(&mut app, &huge)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut app, TOO_LARGE)?;
    assert_eq!(fake.call_count(), 0);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(present(&app, "id:note-close-prompt")?);
    Ok(())
}
