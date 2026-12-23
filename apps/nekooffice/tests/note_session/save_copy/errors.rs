use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

const PATH_INVALID: &str = "The selected path cannot be used as a new file; no file was written.";
const EXTENSION: &str = "The selected file name must end in .md or .mdx; no file was written.";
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

#[test]
fn invalid_paths_and_extensions_fail_before_any_dialog_or_worker() -> Result<(), String> {
    let (mut app, fake) = fake_app(Vec::new())?;
    new_note(&mut app, false)?;
    for (path, expected) in [
        ("relative.md", PATH_INVALID),
        ("/", PATH_INVALID),
        ("/tmp/dir/", PATH_INVALID),
        ("/tmp/./a.md", PATH_INVALID),
        ("/tmp/../a.md", PATH_INVALID),
        ("/tmp/a.txt", EXTENSION),
        ("/tmp/file.md.txt", EXTENSION),
        ("/tmp/no-extension", EXTENSION),
        (
            Box::leak(format!("/tmp/{}.md", "a".repeat(300)).into_boxed_str()),
            PATH_INVALID,
        ),
    ] {
        save_to(&mut app, path)?;
        app.press("id:note-save-copy")?;
        wait_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 0, "path {path:?}");
        assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
        assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    }
    Ok(())
}

#[test]
fn worker_outcomes_map_to_exact_messages_without_touching_tab_state() -> Result<(), String> {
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
        new_note(&mut app, false)?;
        paste(&mut app, "content")?;
        save_to(&mut app, VALID_PATH)?;
        app.press("id:note-save-copy")?;
        wait_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 1, "outcome {outcome:?}");
        assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
        assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
        assert_eq!(view_text(&app, "id:note-save"), "Save (disabled)");
        assert_eq!(view_text(&app, "id:note-save-reason"), SAVE_REASON);
    }
    assert!(!UNCONFIRMED.contains("no file"));
    assert!(TARGET_EXISTS.contains("nothing was overwritten"));
    Ok(())
}

#[test]
fn worker_panic_reports_unknown_and_releases_the_copy_lease() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![
        PortStep::Panic,
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_error(&mut app, WORKER_PANIC)?;
    assert!(!WORKER_PANIC.contains("no file"));
    assert_eq!(fake.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);

    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2, "panic must release the worker lease");
    Ok(())
}

#[test]
fn ticket_exhaustion_is_fail_closed_with_zero_dialog_and_zero_worker() -> Result<(), String> {
    let fake = FakePort::new(Vec::new());
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let mut app = start_save_app(port, Some(u64::MAX), None)?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_error(&mut app, TICKET_EXHAUSTED)?;
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    assert!(!present(&app, "id:note-save-copy-pending")?);
    assert!(!present(&app, "id:note-save-copy-running")?);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);

    let fake = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let mut edge = start_save_app(port, Some(u64::MAX - 1), None)?;
    new_note(&mut edge, false)?;
    save_to(&mut edge, VALID_PATH)?;
    edge.press("id:note-save-copy")?;
    wait_status(&mut edge, SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 1);
    edge.press("id:note-save-copy")?;
    wait_error(&mut edge, TICKET_EXHAUSTED)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(edge.screen().file_requests().len(), 1);
    Ok(())
}

#[test]
fn default_unavailable_selected_file_port_fails_closed() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_error(&mut app, OS_ERROR)?;
    assert_eq!(app.screen().file_requests().len(), 1);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-save"), "Save (disabled)");
    assert_eq!(view_text(&app, "id:note-save-reason"), SAVE_REASON);
    Ok(())
}

#[test]
fn app_props_old_constructors_and_selected_file_pointer_equality() {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let first = AppProps::new(StartupPlan::empty(), Arc::clone(&probe));
    let same = AppProps::new(StartupPlan::empty(), Arc::clone(&probe));
    assert!(first == same, "default unavailable ports share one pointer");
    let pending = nekooffice_app::startup_migration::pending_open::parse_invocation(
        &[],
        None::<&std::path::Path>,
    );
    let old_pending =
        AppProps::with_pending_open(StartupPlan::empty(), Arc::clone(&probe), pending);
    assert!(old_pending == old_pending.clone());

    let shared: Arc<dyn SelectedFilePort> = Arc::new(FakePort::new(Vec::new()));
    let other: Arc<dyn SelectedFilePort> = Arc::new(FakePort::new(Vec::new()));
    let a = AppProps::new(StartupPlan::empty(), Arc::clone(&probe))
        .with_selected_file_port(Arc::clone(&shared));
    let b = AppProps::new(StartupPlan::empty(), Arc::clone(&probe))
        .with_selected_file_port(Arc::clone(&shared));
    let c = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(other);
    assert!(a == b, "same injected port compares by pointer");
    assert!(a != c, "different injected port compares unequal");
}

#[test]
fn note_over_eight_mib_fails_before_worker() -> Result<(), String> {
    let (mut app, fake) = fake_app(Vec::new())?;
    new_note(&mut app, false)?;
    let huge = "a".repeat(8_388_609);
    paste(&mut app, &huge)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_error(&mut app, TOO_LARGE)?;
    assert_eq!(fake.call_count(), 0);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert!(present(&app, "id:note-save-copy-error")?);
    Ok(())
}
