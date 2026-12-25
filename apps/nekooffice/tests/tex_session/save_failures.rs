use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use std::path::PathBuf;

const NOT_TEX: &str = "The selected file name must end in .tex; no file was written.";
const NOT_CREATED: &str = "The file could not be saved; no file was written.";
const EXISTS: &str = "The selected file already exists; nothing was overwritten.";
const CANCELLED: &str = "Save cancelled; no file was written.";
const UNKNOWN: &str = "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.";
const BLOCKED: &str = "Save is unavailable while another operation is in progress.";

#[test]
fn target_validation_precedes_docs_ticket_and_port() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Panic]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    for (path, expected) in [
        ("/tmp/not-tex.md", NOT_TEX),
        ("/tmp/../escape.tex", NOT_CREATED),
        ("/tmp/trailing.tex/", NOT_CREATED),
    ] {
        app.on_pick_save_path(Some(PathBuf::from(path)))?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", expected)?;
        assert_eq!(fake.call_count(), 0, "{path}");
        assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
        assert!(present(&app, "id:tex-source-badge")?);
        assert!(enabled(&app, "id:tex-save")?);
    }
    Ok(())
}

#[test]
fn not_created_and_exists_outcomes_are_retryable_unbound() -> Result<(), String> {
    let cases = [
        (SelectedFileWriteOutcome::TargetExists, EXISTS),
        (SelectedFileWriteOutcome::TargetConflict, NOT_CREATED),
        (SelectedFileWriteOutcome::Failed, NOT_CREATED),
        (SelectedFileWriteOutcome::ParentMissing, NOT_CREATED),
        (SelectedFileWriteOutcome::ParentNotDirectory, NOT_CREATED),
        (SelectedFileWriteOutcome::UnsafePath, NOT_CREATED),
        (SelectedFileWriteOutcome::PermissionDenied, NOT_CREATED),
        (SelectedFileWriteOutcome::Unsupported, NOT_CREATED),
        (SelectedFileWriteOutcome::Unavailable, NOT_CREATED),
        (SelectedFileWriteOutcome::Cancelled, CANCELLED),
    ];
    for (outcome, expected) in cases {
        let fake = ScriptedSavePort::new(vec![PortStep::Immediate(not_created(outcome))]);
        let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
        new_tex(&mut app)?;
        paste(&mut app, "body")?;
        app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-failure.tex")))?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", expected)?;
        assert_eq!(fake.call_count(), 1);
        assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
        assert!(present(&app, "id:tex-source-badge")?);
        assert!(enabled(&app, "id:tex-save")?);
        assert!(!present(&app, "id:tex-save-reason")?);
    }
    Ok(())
}

#[test]
fn unknown_and_panic_fail_closed_and_reconciling_survives_note_save_and_switch()
-> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![
        PortStep::Immediate(not_created(SelectedFileWriteOutcome::Unconfirmed)),
        PortStep::Immediate(created()),
    ]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    new_tex(&mut app)?;
    paste(&mut app, "tex-body")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-unknown.tex")))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", UNKNOWN)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX • ?");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(!enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-status")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    assert!(!present(&app, "id:tex-save-pending")?);
    assert!(!present(&app, "id:tex-save-running")?);

    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-note-after-unknown.md")))?;
    app.press("id:note-save")?;
    wait_text(
        &mut app,
        "id:note-save-status",
        "Saved to the selected file.",
    )?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "tex-body");
    wait_text(&mut app, "id:tex-save-error", UNKNOWN)?;
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(!enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    assert!(!present(&app, "id:tex-save-status")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX • ?");

    app.press("id:note-tab-close-1")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    wait_text(
        &mut app,
        "id:note-close-blocked",
        "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);

    let panic_fake = ScriptedSavePort::new(vec![PortStep::Panic]);
    let mut panic = start_english_with_save_port(Arc::new(panic_fake))?;
    new_tex(&mut panic)?;
    panic.on_pick_save_path(Some(PathBuf::from("/tmp/nko-panic.tex")))?;
    panic.press("id:tex-save")?;
    wait_text(&mut panic, "id:tex-save-error", UNKNOWN)?;
    assert!(!present(&panic, "id:tex-source-badge")?);
    assert!(!enabled(&panic, "id:tex-save")?);
    Ok(())
}

#[test]
fn prompt_and_ime_block_tex_save_before_any_dialog_or_port() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Panic]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    new_tex(&mut app)?;
    paste(&mut app, "draft")?;
    app.compose("id:tex-editor", "ni")?;
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BLOCKED);
    let requests = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    assert_eq!(app.screen().file_requests().len(), requests);
    assert_eq!(fake.call_count(), 0);
    app.compose("id:tex-editor", "")?;
    assert!(enabled(&app, "id:tex-save")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BLOCKED);
    let requests = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    assert_eq!(app.screen().file_requests().len(), requests);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}
