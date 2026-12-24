use super::*;
use std::time::Duration;

use nekooffice_platform::ExistingFileCheckOutcome as Outcome;

#[test]
fn bound_dirty_save_checks_without_dialog_and_refuses_unsafe_replace() -> Result<(), String> {
    let (mut app, selected, existing) =
        start_bound_dirty_app(vec![ExistingStep::Immediate(Outcome::MatchesBaseline)])?;
    let dialogs_before = dialog_request_count(&app);
    assert_eq!(dialogs_before, 1);
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        BOUND_SAVE_LABEL
    );
    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_UNSAFE_REPLACE)?;
    let calls = existing.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, OsString::from(VALID_PATH));
    assert_eq!(calls[0].baseline, test_baseline());
    assert!(calls[0].attempt > 0);
    assert!(!calls[0].cancel.is_cancelled());
    assert_eq!(selected.call_count(), 1);
    assert_eq!(dialog_request_count(&app), dialogs_before);
    assert!(!present(&app, "id:note-save-status")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-reason")?);
    for forbidden in ["Saved", "saved to", "Replaced", "Updated", "Save complete"] {
        assert!(!BOUND_SAVE_UNSAFE_REPLACE.contains(forbidden));
    }
    Ok(())
}

#[test]
fn every_existing_check_outcome_maps_exact_and_allows_retry() -> Result<(), String> {
    let cases = [
        (Outcome::MatchesBaseline, BOUND_SAVE_UNSAFE_REPLACE),
        (Outcome::Changed, BOUND_SAVE_CHANGED),
        (Outcome::Missing, BOUND_SAVE_MISSING),
        (Outcome::Unsafe, BOUND_SAVE_UNSAFE),
        (Outcome::ParentMissing, BOUND_SAVE_PARENT_MISSING),
        (Outcome::ParentNotDirectory, BOUND_SAVE_PARENT_NOT_DIRECTORY),
        (Outcome::UnsafePath, BOUND_SAVE_UNSAFE_PATH),
        (Outcome::PermissionDenied, BOUND_SAVE_PERMISSION),
        (Outcome::Unsupported, BOUND_SAVE_UNSUPPORTED),
        (Outcome::Unavailable, BOUND_SAVE_OS_ERROR),
        (Outcome::Failed, BOUND_SAVE_OS_ERROR),
        (Outcome::Cancelled, BOUND_SAVE_CANCELLED),
    ];
    let steps = cases
        .iter()
        .map(|(outcome, _)| ExistingStep::Immediate(*outcome))
        .collect();
    let (mut app, selected, existing) = start_bound_dirty_app(steps)?;
    let mut last_attempt = 0;
    for (index, (outcome, expected)) in cases.iter().enumerate() {
        app.press("id:note-save")?;
        wait_save_error(&mut app, expected)?;
        let calls = existing.calls();
        assert_eq!(calls.len(), index + 1, "{outcome:?}");
        assert!(calls[index].attempt > last_attempt, "{outcome:?}");
        last_attempt = calls[index].attempt;
        assert_eq!(calls[index].target, OsString::from(VALID_PATH));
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
fn editing_during_bound_check_keeps_new_dirty_revision_and_allows_retry() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, _selected, existing) = start_bound_dirty_app(vec![
        ExistingStep::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Changed,
        },
        ExistingStep::Immediate(Outcome::Missing),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    let before_rev = view_text(&app, "id:note-revision");
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), CHECKING);
    assert!(!present(&app, "id:note-save-pending")?);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_SAVE_PENDING);
    app.type_text("id:note-editor", "!")?;
    assert_ne!(view_text(&app, "id:note-revision"), before_rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(present(&app, "id:note-save-running")?);
    gate.release();
    wait_save_error(&mut app, BOUND_SAVE_CHANGED)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-close-blocked")?);
    let first_attempt = existing.calls()[0].attempt;
    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_MISSING)?;
    let calls = existing.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].attempt > first_attempt);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    Ok(())
}

#[test]
fn worker_panic_is_retryable_failed_not_reconcile_lock() -> Result<(), String> {
    let (mut app, _selected, existing) = start_bound_dirty_app(vec![
        ExistingStep::Panic,
        ExistingStep::Immediate(Outcome::Changed),
    ])?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_WORKER_PANIC)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!view_text(&app, "id:note-tab-1").contains('?'));
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-status")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes."
    );
    assert_eq!(view_text(&app, "id:note-close-save"), SAVE_DISABLED);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_CHANGED)?;
    assert_eq!(existing.call_count(), 2);
    Ok(())
}

#[test]
fn failed_bound_save_allows_save_copy_and_close_without_reconcile_block() -> Result<(), String> {
    let (mut app, selected, existing) = start_existing_app(
        vec![
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
        ],
        vec![ExistingStep::Immediate(Outcome::Missing)],
    )?;
    make_bound_dirty(&mut app, &selected, &existing)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_MISSING)?;
    save_path(&mut app, "/tmp/nko-save-existing/copy.md")?;
    app.press("id:note-save-copy")?;
    wait_text(&mut app, "id:note-save-copy-status", SUCCESS_TEXT)?;
    assert_eq!(selected.call_count(), 2);
    assert_eq!(selected.calls()[1].bytes, b"changed");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(view_text(&app, "id:note-close-save"), SAVE_DISABLED);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-editor")?);
    Ok(())
}

#[test]
fn bound_save_error_and_dirty_controls_fit_960x640() -> Result<(), String> {
    let (mut app, _selected, _existing) =
        start_bound_dirty_app(vec![ExistingStep::Immediate(Outcome::MatchesBaseline)])?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, BOUND_SAVE_UNSAFE_REPLACE)?;
    for selector in [
        "id:note-save",
        "id:note-save-error",
        "id:note-dirty-status",
        "id:note-memory-source-title",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        BOUND_SAVE_LABEL
    );
    Ok(())
}
