use super::*;
use std::time::Duration;

use nekooffice_platform::ExistingFileCheckOutcome as Outcome;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome as ReplaceOutcome;

#[test]
fn every_replace_failure_outcome_maps_exact_and_allows_retry() -> Result<(), String> {
    let cases = [
        (ReplaceOutcome::Changed, REPLACE_CHANGED),
        (ReplaceOutcome::Missing, REPLACE_MISSING),
        (ReplaceOutcome::Unsafe, REPLACE_UNSAFE),
        (ReplaceOutcome::UnsafeMetadata, REPLACE_UNSAFE_METADATA),
        (ReplaceOutcome::UnsafeParent, REPLACE_UNSAFE_PARENT),
        (ReplaceOutcome::ParentMissing, REPLACE_PARENT_MISSING),
        (
            ReplaceOutcome::ParentNotDirectory,
            REPLACE_PARENT_NOT_DIRECTORY,
        ),
        (ReplaceOutcome::UnsafePath, REPLACE_UNSAFE_PATH),
        (ReplaceOutcome::PermissionDenied, REPLACE_PERMISSION),
        (ReplaceOutcome::Unsupported, REPLACE_UNSUPPORTED),
        (ReplaceOutcome::Unavailable, REPLACE_UNSUPPORTED),
        (ReplaceOutcome::RecoveryFailed, REPLACE_RECOVERY_FAILED),
        (ReplaceOutcome::StageFailed, REPLACE_STAGE_FAILED),
        (ReplaceOutcome::Failed, REPLACE_FAILED),
        (ReplaceOutcome::Cancelled, REPLACE_CANCELLED),
    ];
    let existing_steps = cases
        .iter()
        .map(|_| ExistingStep::Immediate(Outcome::MatchesBaseline))
        .collect();
    let replace_steps = cases
        .iter()
        .map(|(outcome, _)| ReplaceStep::Immediate(outcome.clone()))
        .collect();
    let (mut app, selected, existing, replace) =
        start_bound_dirty_app_with_replace(existing_steps, replace_steps)?;
    let mut last_attempt = 0;
    for (index, (outcome, expected)) in cases.iter().enumerate() {
        app.press("id:note-save")?;
        wait_save_error(&mut app, expected)?;
        assert_eq!(existing.call_count(), index + 1, "{outcome:?}");
        assert_eq!(replace.call_count(), index + 1, "{outcome:?}");
        let calls = replace.calls();
        let call = &calls[index];
        assert!(call.attempt > last_attempt, "{outcome:?}");
        last_attempt = call.attempt;
        assert_eq!(call.attempt, existing.calls()[index].attempt);
        assert_eq!(call.target, OsString::from(VALID_PATH));
        assert_eq!(call.baseline, test_baseline());
        assert_eq!(call.bytes, b"changed");
        assert!(!call.cancel.is_cancelled());
        assert_eq!(selected.call_count(), 1);
        assert!(!present(&app, "id:note-save-status")?);
        assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
        assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
        assert!(app.screen().enabled("id:note-save")?);
        assert!(!present(&app, "id:note-save-reason")?);
        for forbidden in [
            "Saved",
            "saved to",
            "overwritten successfully",
            "Replaced",
            "Updated",
        ] {
            assert!(!expected.contains(forbidden), "{outcome:?}: {expected}");
        }
    }
    Ok(())
}

#[test]
fn replace_success_updates_baseline_for_next_save() -> Result<(), String> {
    let new_first = fresh_baseline("replace-success-1");
    let new_second = fresh_baseline("replace-success-2");
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![
            ExistingStep::Immediate(Outcome::MatchesBaseline),
            ExistingStep::Immediate(Outcome::MatchesBaseline),
        ],
        vec![
            ReplaceStep::Immediate(ReplaceOutcome::Replaced {
                baseline: new_first.clone(),
            }),
            ReplaceStep::Immediate(ReplaceOutcome::Replaced {
                baseline: new_second,
            }),
        ],
    )?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(replace.calls()[0].baseline, test_baseline());
    assert_eq!(selected.call_count(), 1);
    assert_eq!(existing.call_count(), 1);

    app.clear("id:note-editor")?;
    paste(&mut app, "second")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    assert_eq!(replace.call_count(), 2);
    assert_eq!(replace.calls()[1].baseline, new_first);
    assert_eq!(replace.calls()[1].bytes, b"second");
    assert_eq!(selected.call_count(), 1);
    Ok(())
}

#[test]
fn editing_during_replace_is_still_dirty_and_updates_baseline() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let new_first = fresh_baseline("replace-still-dirty-1");
    let new_second = fresh_baseline("replace-still-dirty-2");
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![
            ExistingStep::Immediate(Outcome::MatchesBaseline),
            ExistingStep::Immediate(Outcome::MatchesBaseline),
        ],
        vec![
            ReplaceStep::Blocked {
                gate: gate.clone(),
                outcome: ReplaceOutcome::Replaced {
                    baseline: new_first.clone(),
                },
            },
            ReplaceStep::Immediate(ReplaceOutcome::Replaced {
                baseline: new_second,
            }),
        ],
    )?;
    let before_revision = view_text(&app, "id:note-revision");
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(replace.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVING);
    app.clear("id:note-editor")?;
    paste(&mut app, "edited")?;
    assert_ne!(view_text(&app, "id:note-revision"), before_revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_SAVE_PENDING);
    gate.release();
    wait_save_status(&mut app, REPLACE_STILL_DIRTY)?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
    assert_eq!(replace.calls()[0].bytes, b"changed");
    assert_eq!(selected.call_count(), 1);
    assert_eq!(existing.call_count(), 1);

    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    assert_eq!(replace.call_count(), 2);
    let second = &replace.calls()[1];
    assert_eq!(second.baseline, new_first);
    assert_eq!(second.bytes, b"edited");
    assert_eq!(selected.call_count(), 1);
    Ok(())
}

#[test]
fn replace_unknown_locks_without_auto_retry_and_blocks_close() -> Result<(), String> {
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Immediate(ReplaceOutcome::Unknown)],
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_UNKNOWN)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    let tab = view_text(&app, "id:note-tab-1");
    assert!(tab.contains('?'), "{tab}");
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    assert!(!app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-status")?);
    assert!(!REPLACE_UNKNOWN.contains("nothing was overwritten"));
    assert!(!present(&app, "id:note-close-blocked")?);
    app.press_window_close("main")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(existing.call_count(), 1);
    Ok(())
}

#[test]
fn replace_worker_panic_maps_unknown_lock_without_retry() -> Result<(), String> {
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Panic],
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_WORKER_PANIC)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert!(view_text(&app, "id:note-tab-1").contains('?'));
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    assert!(!present(&app, "id:note-save-status")?);
    assert!(!REPLACE_WORKER_PANIC.contains("nothing was overwritten"));
    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert_eq!(replace.call_count(), 1);
    Ok(())
}

#[test]
fn oversized_bound_save_fails_before_any_preflight_or_replace_call() -> Result<(), String> {
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        Vec::new(),
    )?;
    app.clear("id:note-editor")?;
    paste(&mut app, &"a".repeat(8_388_609))?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        "The note is larger than the 8 MiB save limit; nothing was overwritten. Use Save a copy to a new file.",
    )?;
    assert_eq!(existing.call_count(), 0);
    assert_eq!(replace.call_count(), 0);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-save-status")?);
    Ok(())
}

#[test]
fn real_first_save_baseline_then_edit_and_real_replace_overwrites_file() -> Result<(), String> {
    use nekooffice_platform::{
        LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    };
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = crate::open_disk::unique_dir();
    let path = dir.join("first-save-replace.md");
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_existing_file_port(Arc::new(LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(LinuxExistingFileReplacePort::new()))
        .with_history_access(crate::history_fixture::fake_history());
    let mut app = start_with_props(props)?;
    new_note(&mut app, false)?;
    app.on_pick_save_path(Some(path.clone()))?;
    paste(&mut app, "first")?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(std::fs::read(&path).expect("first save"), b"first");
    let before = std::fs::metadata(&path).expect("first mode/inode");
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        CLEAN_BOUND_STATUS_TEST
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");

    app.clear("id:note-editor")?;
    paste(&mut app, "overwritten")?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, REPLACE_SAVED)?;
    assert_eq!(std::fs::read(&path).expect("replaced"), b"overwritten");
    let after = std::fs::metadata(&path).expect("after mode/inode");
    assert_ne!(after.ino(), before.ino());
    assert_eq!(
        after.permissions().mode() & 0o777,
        before.permissions().mode() & 0o777
    );
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        CLEAN_BOUND_STATUS_TEST
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    Ok(())
}

const CLEAN_BOUND_STATUS_TEST: &str = "No unsaved changes (saved to file).";
