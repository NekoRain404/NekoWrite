use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nekooffice_platform::ExistingFileCheckOutcome as Outcome;
use nekooffice_platform::SelectedFilePort;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome as ReplaceOutcome;

#[test]
fn bound_replace_running_blocks_actions_and_clears_close_block_on_result() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, _selected, existing, replace) = start_bound_dirty_app_with_replace(
        vec![ExistingStep::Immediate(Outcome::MatchesBaseline)],
        vec![ReplaceStep::Blocked {
            gate: gate.clone(),
            outcome: ReplaceOutcome::Changed,
        }],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert!(replace.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVING);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_SAVE_PENDING);
    assert!(!present(&app, "id:note-save-pending")?);
    assert!(!present(&app, "id:note-save-status")?);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        SAVE_DISABLED
    );
    assert_visible_layout(&app, "id:note-save-running")?;
    assert_visible_layout(&app, "id:note-save-reason")?;
    assert_visible_layout(&app, "id:note-save")?;

    let dialogs = dialog_request_count(&app);
    assert!(!app.screen().enabled("id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    assert!(!app.screen().enabled("id:command-home")?);
    let _ = app.press("id:note-save");
    let _ = app.press("id:note-save-copy");
    let _ = app.press("id:note-rename");
    let _ = app.press("id:command-home");
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 1);
    assert_eq!(dialog_request_count(&app), dialogs);
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_SAVE_PENDING);

    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    app.press_window_close("main")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!existing.calls()[0].cancel.is_cancelled());
    assert!(!replace.calls()[0].cancel.is_cancelled());

    gate.release();
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert!(!present(&app, "id:note-close-blocked")?);
    assert_eq!(view_text(&app, "id:note-save"), BOUND_SAVE_LABEL);
    assert!(app.screen().enabled("id:note-save")?);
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
fn bound_save_and_copy_share_lease_with_busy_reasons() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, selected, existing) = start_existing_app(
        vec![
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
            PortStep::Blocked {
                gate: gate.clone(),
                outcome: SelectedFileWriteOutcome::Created,
            },
        ],
        vec![ExistingStep::Immediate(Outcome::Changed)],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    make_bound_dirty(&mut app, &selected, &existing)?;
    let dialogs_before_copy = dialog_request_count(&app);
    save_path(&mut app, "/tmp/nko-save-existing/copy.md")?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(selected.wait_calls(2, Duration::from_secs(5)));
    let dialogs = dialog_request_count(&app);
    assert_eq!(dialogs, dialogs_before_copy + 1);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_COPY_PENDING);
    assert!(app.press("id:note-save").is_err());
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_COPY_PENDING);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_LEASE_BUSY);
    assert!(app.press("id:note-save").is_err());
    assert_eq!(existing.call_count(), 0);
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_LEASE_BUSY);

    gate.release();
    app.settle();
    wait_until(
        &mut app,
        |app| app.screen().enabled("id:note-save").unwrap_or(false),
        "bound save lease released",
    )?;
    assert_eq!(dialog_request_count(&app), dialogs);
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(dialog_request_count(&app), dialogs);
    Ok(())
}

#[test]
fn ctrl_s_bound_branch_feedback_clear_and_background_close_preserve() -> Result<(), String> {
    let (mut app, selected, existing) = start_existing_app(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
        vec![
            ExistingStep::Immediate(Outcome::Changed),
            ExistingStep::Immediate(Outcome::Missing),
            ExistingStep::Immediate(Outcome::PermissionDenied),
        ],
    )?;
    make_bound_dirty(&mut app, &selected, &existing)?;
    let dialogs = dialog_request_count(&app);
    app.press_key("mod+s")?;
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(dialog_request_count(&app), dialogs);
    assert_eq!(selected.call_count(), 1);

    app.type_text("id:note-editor", "?")?;
    assert!(!present(&app, "id:note-save-error")?);
    app.press("id:note-save")?;
    wait_save_error(&mut app, REPLACE_MISSING)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:note-save-error")?);

    let (mut app, selected, existing) = start_existing_app(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
        vec![ExistingStep::Immediate(Outcome::PermissionDenied)],
    )?;
    new_note(&mut app, false)?; // #1
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 background clean
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    paste(&mut app, "changed")?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, PREFLIGHT_PERMISSION)?;
    assert_eq!(selected.call_count(), 1);
    assert_eq!(existing.call_count(), 1);
    app.press("id:note-tab-close-2")?;
    app.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-save-error"), PREFLIGHT_PERMISSION);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-save-error")?);
    assert!(!present(&app, "id:note-save-status")?);
    Ok(())
}

#[test]
fn previous_reconcile_lock_still_blocks_bound_save_and_close() -> Result<(), String> {
    let (mut app, selected, existing) = start_existing_app(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Unconfirmed)],
        vec![ExistingStep::Immediate(Outcome::Changed)],
    )?;
    new_note(&mut app, false)?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, UNKNOWN)?;
    assert_eq!(existing.call_count(), 0);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert_eq!(existing.call_count(), 0);
    Ok(())
}

struct OldOnlySelected {
    calls: Arc<AtomicUsize>,
}

impl SelectedFilePort for OldOnlySelected {
    fn write_new_file(
        &self,
        _request: &nekooffice_platform::SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        SelectedFileWriteOutcome::Created
    }
}

#[test]
fn old_fake_default_baseline_method_fails_closed_without_binding() -> Result<(), String> {
    let old_calls = Arc::new(AtomicUsize::new(0));
    let selected: Arc<dyn SelectedFilePort> = Arc::new(OldOnlySelected {
        calls: Arc::clone(&old_calls),
    });
    let existing = FakeExistingPort::new(vec![ExistingStep::Immediate(Outcome::Changed)]);
    let existing_port: Arc<dyn ExistingFileCheckPort> = Arc::new(existing.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected)
        .with_existing_file_port(existing_port);
    let mut app = start_with_props(props)?;
    new_note(&mut app, false)?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        "The file could not be saved because of an operating-system error; no file was created.",
    )?;
    assert_eq!(old_calls.load(Ordering::SeqCst), 0);
    assert_eq!(existing.call_count(), 0);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_CLEAN);
    Ok(())
}

#[test]
fn bound_checking_blocks_tab_switch_and_home_entries_without_state_changes() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, selected, existing) = start_existing_app(
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
        vec![ExistingStep::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Changed,
        }],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // #1 MD
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX background
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    paste(&mut app, "changed")?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVING);
    let dialogs = dialog_request_count(&app);

    assert!(!app.screen().enabled("id:note-tab-2")?);
    let _ = app.press("id:note-tab-2");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX");
    for selector in [
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-open-file",
        "id:check-data-locations",
    ] {
        assert!(
            !present(&app, selector)?,
            "{selector} hidden during document"
        );
        let _ = app.press(selector);
    }
    assert!(!present(&app, "id:page-home")?);
    assert!(!present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(app.picks().is_empty());
    assert_eq!(dialog_request_count(&app), dialogs);
    assert_eq!(selected.call_count(), 1);
    assert_eq!(existing.call_count(), 1);

    app.press("id:note-tab-close-2")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");

    gate.release();
    wait_save_error(&mut app, REPLACE_CHANGED)?;
    assert!(!present(&app, "id:note-close-blocked")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert!(app.screen().enabled("id:note-tab-2")?);
    assert_eq!(existing.call_count(), 1);
    Ok(())
}
