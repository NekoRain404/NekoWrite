use super::*;
use std::time::Duration;

use nekooffice_platform::ExistingFileCheckOutcome as Outcome;

#[test]
fn preflight_match_calls_default_unavailable_replace_without_any_write() -> Result<(), String> {
    let (mut app, selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        Vec::new(),
    )?;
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
    wait_save_error(&mut app, REPLACE_UNSUPPORTED)?;
    let checks = existing.calls();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].target, OsString::from(VALID_PATH));
    assert_eq!(checks[0].baseline, test_baseline());
    assert!(checks[0].attempt > 0);
    assert!(!checks[0].cancel.is_cancelled());
    let replacements = replace.calls();
    assert_eq!(replacements.len(), 1);
    assert_eq!(replacements[0].target, OsString::from(VALID_PATH));
    assert_eq!(replacements[0].baseline, checks[0].baseline);
    assert_eq!(replacements[0].bytes, b"changed");
    assert_eq!(replacements[0].attempt, checks[0].attempt);
    assert!(!replacements[0].cancel.is_cancelled());
    assert_eq!(selected.call_count(), 1);
    assert_eq!(dialog_request_count(&app), dialogs_before);
    assert!(!present(&app, "id:note-save-status")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-reason")?);
    for forbidden in ["Saved", "saved to", "Replaced", "Updated", "Save complete"] {
        assert!(!REPLACE_UNSUPPORTED.contains(forbidden));
    }
    Ok(())
}

#[test]
fn every_preflight_non_match_maps_exact_without_calling_replace_or_selected() -> Result<(), String>
{
    let cases = [
        (Outcome::Changed, REPLACE_CHANGED),
        (Outcome::Missing, REPLACE_MISSING),
        (Outcome::Unsafe, PREFLIGHT_UNSAFE),
        (Outcome::ParentMissing, REPLACE_PARENT_MISSING),
        (Outcome::ParentNotDirectory, REPLACE_PARENT_NOT_DIRECTORY),
        (Outcome::UnsafePath, REPLACE_UNSAFE_PATH),
        (Outcome::PermissionDenied, PREFLIGHT_PERMISSION),
        (Outcome::Unsupported, PREFLIGHT_UNSUPPORTED),
        (Outcome::Unavailable, PREFLIGHT_OS_ERROR),
        (Outcome::Failed, PREFLIGHT_OS_ERROR),
        (Outcome::Cancelled, REPLACE_CANCELLED),
    ];
    let steps = cases
        .iter()
        .map(|(outcome, _)| ExistingStep::Immediate(*outcome))
        .collect();
    let (mut app, selected, existing, replace) =
        start_bound_dirty_app_with_replace(steps, Vec::new())?;
    let mut last_attempt = 0;
    for (index, (outcome, expected)) in cases.iter().enumerate() {
        app.press("id:note-save")?;
        wait_save_error(&mut app, expected)?;
        let calls = existing.calls();
        assert_eq!(calls.len(), index + 1, "{outcome:?}");
        assert!(calls[index].attempt > last_attempt, "{outcome:?}");
        last_attempt = calls[index].attempt;
        assert_eq!(calls[index].target, OsString::from(VALID_PATH));
        assert_eq!(replace.call_count(), 0, "{outcome:?}");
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
fn editing_during_bound_worker_keeps_new_dirty_revision_and_allows_retry() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, _selected, existing, _replace) = start_bound_dirty_app_with_replace(
        vec![
            ExistingStep::Blocked {
                gate: gate.clone(),
                outcome: Outcome::Changed,
            },
            ExistingStep::Immediate(Outcome::Missing),
        ],
        Vec::new(),
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    let before_rev = view_text(&app, "id:note-revision");
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVING);
    assert!(!present(&app, "id:note-save-pending")?);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_SAVE_PENDING);
    app.type_text("id:note-editor", "!")?;
    assert_ne!(view_text(&app, "id:note-revision"), before_rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(present(&app, "id:note-save-running")?);
    gate.release();
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-close-blocked")?);
    let first_attempt = existing.calls()[0].attempt;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_MISSING)?;
    let calls = existing.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].attempt > first_attempt);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    Ok(())
}

#[test]
fn worker_panic_maps_to_unknown_reconcile_lock() -> Result<(), String> {
    let (mut app, selected, existing, replace) =
        start_bound_dirty_app_with_replace(vec![ExistingStep::Panic], Vec::new())?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_WORKER_PANIC)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 0);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    let tab = view_text(&app, "id:note-tab-1");
    assert!(tab.starts_with("#1 Untitled MD"), "{tab}");
    assert!(tab.contains('?'), "{tab}");
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    assert!(!app.screen().enabled("id:note-save")?);
    assert!(!present(&app, "id:note-save-status")?);

    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-save-error"), REPLACE_WORKER_PANIC);
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 0);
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
    wait_save_error(&mut app, REPLACE_MISSING)?;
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
    let (mut app, _selected, _existing, _replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        Vec::new(),
    )?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_UNSUPPORTED)?;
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

#[test]
fn omitted_replace_port_defaults_unavailable_with_zero_writes() -> Result<(), String> {
    let selected = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let existing = FakeExistingPort::new(vec![ExistingStep::Immediate(Outcome::MatchesBaseline)]);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(selected.clone()))
        .with_existing_file_port(Arc::new(existing.clone()))
        .with_history_access(crate::history_fixture::fake_history());
    let mut app = start_with_props(props)?;
    make_bound_dirty(&mut app, &selected, &existing)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_UNSUPPORTED)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-save-status")?);
    Ok(())
}
