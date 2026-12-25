use super::overwrite_support::*;
use super::support::*;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome;
use nekooffice_platform::{ExistingFileCheckOutcome, LinuxExistingFilePort, LinuxSelectedFilePort};
use std::sync::Arc;

const SAVED_FIRST: &str = "Saved to the selected file.";
const CHANGED: &str = "The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.";
const MISSING: &str = "The saved file or its folder no longer exists; nothing was overwritten. Your edits are still unsaved.";
const UNSAFE: &str = "The saved file or its folder is not safe for replacement; nothing was overwritten. Your edits are still unsaved.";
const PERMISSION: &str = "The file could not be overwritten: permission denied; nothing was overwritten. Your edits are still unsaved.";
const FAILED: &str = "The file could not be overwritten because of an operating-system error; nothing was overwritten. Your edits are still unsaved.";
const CANCELLED: &str = "Save cancelled; nothing was overwritten.";
const UNKNOWN: &str = "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.";
const RECONCILING: &str = "Save result unconfirmed — saving and closing are blocked.";

#[test]
fn preflight_failures_never_call_replace_and_preserve_dirty() -> Result<(), String> {
    let cases = [
        (ExistingFileCheckOutcome::Changed, CHANGED),
        (ExistingFileCheckOutcome::Missing, MISSING),
        (ExistingFileCheckOutcome::Unsafe, UNSAFE),
        (ExistingFileCheckOutcome::UnsafePath, UNSAFE),
        (ExistingFileCheckOutcome::ParentMissing, MISSING),
        (ExistingFileCheckOutcome::ParentNotDirectory, UNSAFE),
        (ExistingFileCheckOutcome::PermissionDenied, PERMISSION),
        (ExistingFileCheckOutcome::Unsupported, FAILED),
        (ExistingFileCheckOutcome::Unavailable, FAILED),
        (ExistingFileCheckOutcome::Failed, FAILED),
        (ExistingFileCheckOutcome::Cancelled, CANCELLED),
    ];
    for (outcome, expected) in cases {
        let fixture = ReplaceFixture::new("preflight-failure")?;
        let target = fixture.path("doc.tex");
        let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(outcome)]);
        let replace = ScriptedReplacePort::new(Vec::new());
        let mut app = start_english_with_ports(
            Arc::new(LinuxSelectedFilePort::new()),
            Arc::new(check.clone()),
            Arc::new(replace.clone()),
        )?;
        new_tex(&mut app)?;
        paste(&mut app, "first")?;
        app.on_pick_save_path(Some(target.clone()))?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
        paste(&mut app, "second")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", expected)?;
        assert_eq!(replace.call_count(), 0, "{outcome:?}");
        assert_eq!(check.call_count(), 1, "{outcome:?}");
        assert_eq!(
            std::fs::read(&target).map_err(|error| error.to_string())?,
            b"first",
            "{outcome:?}"
        );
        assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
        assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex •");
        assert!(enabled(&app, "id:tex-save")?);
        assert!(!present(&app, "id:tex-save-reason")?);
    }
    Ok(())
}

#[test]
fn replace_failures_preserve_dirty_and_do_not_claim_success() -> Result<(), String> {
    let cases = [
        (ExistingFileReplaceOutcome::Changed, CHANGED),
        (ExistingFileReplaceOutcome::Missing, MISSING),
        (ExistingFileReplaceOutcome::Unsafe, UNSAFE),
        (ExistingFileReplaceOutcome::UnsafeMetadata, UNSAFE),
        (ExistingFileReplaceOutcome::UnsafeParent, UNSAFE),
        (ExistingFileReplaceOutcome::UnsafePath, UNSAFE),
        (ExistingFileReplaceOutcome::ParentMissing, MISSING),
        (ExistingFileReplaceOutcome::ParentNotDirectory, UNSAFE),
        (ExistingFileReplaceOutcome::PermissionDenied, PERMISSION),
        (ExistingFileReplaceOutcome::Unsupported, FAILED),
        (ExistingFileReplaceOutcome::Unavailable, FAILED),
        (ExistingFileReplaceOutcome::RecoveryFailed, FAILED),
        (ExistingFileReplaceOutcome::StageFailed, FAILED),
        (ExistingFileReplaceOutcome::Failed, FAILED),
        (ExistingFileReplaceOutcome::Cancelled, CANCELLED),
    ];
    for (outcome, expected) in cases {
        let fixture = ReplaceFixture::new("replace-failure")?;
        let target = fixture.path("doc.tex");
        let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(
            ExistingFileCheckOutcome::MatchesBaseline,
        )]);
        let replace = ScriptedReplacePort::new(vec![ReplaceStep::Immediate(outcome.clone())]);
        let mut app = start_english_with_ports(
            Arc::new(LinuxSelectedFilePort::new()),
            Arc::new(check),
            Arc::new(replace.clone()),
        )?;
        new_tex(&mut app)?;
        paste(&mut app, "first")?;
        app.on_pick_save_path(Some(target.clone()))?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
        paste(&mut app, "second")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", expected)?;
        assert_eq!(replace.call_count(), 1, "{outcome:?}");
        assert_eq!(
            std::fs::read(&target).map_err(|error| error.to_string())?,
            b"first",
            "{outcome:?}"
        );
        assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
        assert!(!present(&app, "id:tex-save-status")?);
        assert!(enabled(&app, "id:tex-save")?);
    }
    Ok(())
}

#[test]
fn unknown_and_panic_reconcile_and_block_close() -> Result<(), String> {
    for panic in [false, true] {
        let fixture = ReplaceFixture::new("unknown")?;
        let target = fixture.path("doc.tex");
        let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(
            ExistingFileCheckOutcome::MatchesBaseline,
        )]);
        let replace = if panic {
            ScriptedReplacePort::new(vec![ReplaceStep::Panic])
        } else {
            ScriptedReplacePort::new(vec![ReplaceStep::Immediate(
                ExistingFileReplaceOutcome::Unknown,
            )])
        };
        let mut app = start_english_with_ports(
            Arc::new(LinuxSelectedFilePort::new()),
            Arc::new(check),
            Arc::new(replace),
        )?;
        new_tex(&mut app)?;
        paste(&mut app, "first")?;
        app.on_pick_save_path(Some(target))?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
        paste(&mut app, "second")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", UNKNOWN)?;
        assert_eq!(text(&app, "id:tex-dirty-status"), RECONCILING);
        assert!(!enabled(&app, "id:tex-save")?);
        assert!(!present(&app, "id:tex-save-reason")?);
        assert!(!present(&app, "id:tex-save-status")?);
        app.press("id:note-tab-close-1")?;
        assert!(!present(&app, "id:note-close-prompt")?);
        wait_text(
            &mut app,
            "id:note-close-blocked",
            "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.",
        )?;
        assert!(present(&app, "id:note-tab-1")?);
    }
    Ok(())
}

#[test]
fn real_linux_check_changed_never_calls_replace() -> Result<(), String> {
    let fixture = ReplaceFixture::new("real-check-changed")?;
    let target = fixture.path("doc.tex");
    let counting = CountingReplacePort::new();
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(counting.clone()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "first")?;
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    std::fs::write(&target, b"outside bytes").map_err(|error| error.to_string())?;
    paste(&mut app, "second")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", CHANGED)?;
    assert_eq!(counting.count(), 0);
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        b"outside bytes"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex •");
    Ok(())
}
