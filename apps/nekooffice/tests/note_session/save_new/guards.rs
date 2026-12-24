use super::*;

#[test]
fn worker_running_allows_edits_still_dirty_blocks_actions_and_keeps_lease() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = start_save_new_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "old")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), SAVE_RUNNING);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_SAVE_PENDING);

    let calls_before = fake.call_count();
    let requests_before = app.screen().file_requests().len();
    assert!(!app.screen().enabled("id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    assert!(!app.screen().enabled("id:command-home")?);
    assert!(!app.screen().enabled("id:command-templates")?);
    let _ = app.press("id:note-save-copy");
    let _ = app.press("id:note-rename");
    let _ = app.press("id:command-home");
    let _ = app.press("id:command-templates");
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_SAVE_PENDING);
    assert_eq!(fake.call_count(), calls_before);
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert!(present(&app, "id:note-save-running")?);

    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    app.press_window_close("main")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-save-running")?);

    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "old!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(present(&app, "id:note-save-running")?);

    gate.release();
    wait_save_status(&mut app, STILL_DIRTY_STATUS)?;
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].bytes, b"old");
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-save"), "Save");
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );

    // A later accepted edit clears only the old Save feedback, not the
    // target-bound state or the dirty status.
    app.type_text("id:note-editor", "?")?;
    assert_eq!(editor_text(&app), "old!?");
    assert!(!present(&app, "id:note-save-status")?);
    assert!(!present(&app, "id:note-save-error")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-save"), "Save");
    assert!(!present(&app, "id:note-save-reason")?);
    Ok(())
}

#[test]
fn save_start_cancels_uncommitted_rename_and_keeps_body_and_title() -> Result<(), String> {
    let (mut app, fake) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "body")?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    app.paste(
        "id:note-rename-input",
        &nsh_core::PasteEvent::new("Uncommitted"),
    )?;
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert!(!present(&app, "id:note-rename-input")?);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(editor_text(&app), "body");
    assert_eq!(fake.calls()[0].bytes, b"body");
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    Ok(())
}

#[test]
fn save_result_feedback_clears_on_ime_commit_undo_redo_nav_switch_and_new() -> Result<(), String> {
    let (mut edit, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut edit, false)?;
    paste_editor(&mut edit, "base")?;
    save_path(&mut edit, VALID_PATH)?;
    edit.press("id:note-save")?;
    wait_save_error(&mut edit, TARGET_EXISTS)?;
    edit.type_text("id:note-editor", "!")?;
    assert!(!present(&edit, "id:note-save-error")?);
    assert!(!present(&edit, "id:note-save-status")?);
    assert_eq!(view_text(&edit, "id:note-save"), SAVE_AVAILABLE);

    let (mut ime, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut ime, false)?;
    paste_editor(&mut ime, "base")?;
    save_path(&mut ime, VALID_PATH)?;
    ime.press("id:note-save")?;
    wait_save_error(&mut ime, TARGET_EXISTS)?;
    ime.compose("id:note-editor", "ni")?;
    ime.press_key("enter")?;
    assert!(!present(&ime, "id:note-save-error")?);
    assert_eq!(view_text(&ime, "id:note-revision"), "Revision 2");

    let (mut undo, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut undo, false)?;
    paste_editor(&mut undo, "a")?;
    undo.type_text("id:note-editor", "b")?;
    save_path(&mut undo, VALID_PATH)?;
    undo.press("id:note-save")?;
    wait_save_error(&mut undo, TARGET_EXISTS)?;
    undo.press("id:note-undo")?;
    assert!(!present(&undo, "id:note-save-error")?);
    assert_eq!(editor_text(&undo), "a");
    undo.press("id:note-redo")?;
    assert_eq!(editor_text(&undo), "ab");

    let (mut nav, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut nav, false)?;
    paste_editor(&mut nav, "one")?;
    save_path(&mut nav, VALID_PATH)?;
    nav.press("id:note-save")?;
    wait_save_error(&mut nav, TARGET_EXISTS)?;
    nav.press("id:command-home")?;
    nav.wait_for("id:page-home")?;
    nav.press("id:note-tab-1")?;
    nav.wait_for("id:note-editor")?;
    assert!(!present(&nav, "id:note-save-error")?);
    assert!(!present(&nav, "id:note-save-status")?);

    let (mut switcher, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut switcher, false)?;
    paste_editor(&mut switcher, "one")?;
    switcher.press("id:command-home")?;
    switcher.wait_for("id:page-home")?;
    new_note(&mut switcher, true)?;
    paste_editor(&mut switcher, "two")?;
    save_path(&mut switcher, VALID_MDX_PATH)?;
    switcher.press("id:note-save")?;
    wait_save_error(&mut switcher, TARGET_EXISTS)?;
    switcher.press("id:note-tab-1")?;
    switcher.wait_for("id:note-editor")?;
    switcher.press("id:note-tab-2")?;
    switcher.wait_for("id:note-doc-title")?;
    assert!(!present(&switcher, "id:note-save-error")?);

    let (mut new_tab, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut new_tab, false)?;
    paste_editor(&mut new_tab, "one")?;
    save_path(&mut new_tab, VALID_PATH)?;
    new_tab.press("id:note-save")?;
    wait_save_error(&mut new_tab, TARGET_EXISTS)?;
    new_tab.press("id:command-home")?;
    new_tab.wait_for("id:page-home")?;
    new_tab.press("id:note-home-new-mdx")?;
    new_tab.wait_for("id:note-editor")?;
    assert!(!present(&new_tab, "id:note-save-error")?);
    Ok(())
}

#[test]
fn close_prompt_save_reason_uses_prompt_target_not_active_tab() -> Result<(), String> {
    let (mut bound, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut bound, false)?; // #1 bound tab
    save_path(&mut bound, VALID_PATH)?;
    bound.press("id:note-save")?;
    wait_save_status(&mut bound, SAVED_STATUS)?;
    paste_editor(&mut bound, "changed")?;
    assert_eq!(view_text(&bound, "id:note-dirty-status"), BOUND_DIRTY);
    bound.press("id:command-home")?;
    bound.wait_for("id:page-home")?;
    new_note(&mut bound, true)?; // #2 targetless active
    assert_eq!(view_text(&bound, "id:note-dirty-status"), TARGETLESS_CLEAN);
    bound.press("id:note-tab-close-1")?;
    bound.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&bound, "id:note-close-prompt-title"),
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes."
    );
    assert_eq!(
        view_text(&bound, "id:note-close-save-reason"),
        CLOSE_BOUND_REASON
    );
    assert_eq!(view_text(&bound, "id:note-close-save"), SAVE_DISABLED);
    bound.press("id:note-close-cancel")?;
    bound.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    let mut targetless = start_headless()?;
    new_note(&mut targetless, false)?; // #1 dirty targetless
    paste_editor(&mut targetless, "one")?;
    targetless.press("id:command-home")?;
    targetless.wait_for("id:page-home")?;
    new_note(&mut targetless, true)?; // #2 active
    targetless.press("id:note-tab-close-1")?;
    targetless.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&targetless, "id:note-close-save-reason"),
        CLOSE_TARGETLESS_REASON
    );
    assert_eq!(
        view_text(&targetless, "id:note-close-save-copy"),
        "Save a copy…"
    );
    targetless.press("id:note-close-cancel")?;
    targetless.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn save_and_copy_share_one_worker_lease_with_exact_busy_reasons() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = start_save_new_app(vec![
        PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // #1 MD
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_COPY_PENDING);
    assert!(app.press("id:note-save").is_err());
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_COPY_PENDING);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    // The copy was invalidated by navigation, but its worker still owns the
    // shared lease until the gate releases.
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_LEASE_BUSY);
    assert!(app.press("id:note-save").is_err());
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_LEASE_BUSY);
    gate.release();
    app.settle();
    wait_until(
        &mut app,
        |app| app.screen().enabled("id:note-save").unwrap_or(false),
        "save lease released",
    )?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn save_while_copy_pending_is_disabled_and_worker_running_blocks_copy_dialogs() -> Result<(), String>
{
    let gate = Gate::new();
    let (mut app, fake) = start_save_new_app(vec![
        PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert!(!app.screen().enabled("id:note-save-copy")?);
    let requests = app.screen().file_requests().len();
    let _ = app.press("id:note-save-copy");
    assert_eq!(app.screen().file_requests().len(), requests);
    gate.release();
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn ime_pending_blocks_save_and_ctrl_s_reports_the_current_disabled_reason() -> Result<(), String> {
    let (mut app, fake) = start_save_new_app(Vec::new())?;
    new_note(&mut app, false)?;
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), IME_REASON);
    assert!(app.press("id:note-save").is_err());
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_REASON);
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    app.compose("id:note-editor", "")?;
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&app, "id:note-save-reason")?);
    Ok(())
}

#[test]
fn closing_clean_saved_tab_clears_old_save_result_before_next_tab() -> Result<(), String> {
    let (mut app, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?; // #1 MD
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(view_text(&app, "id:note-save-status"), SAVED_STATUS);
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    assert!(!present(&app, "id:note-save-status")?);
    assert!(!present(&app, "id:note-save-error")?);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    Ok(())
}

#[test]
fn save_result_clears_stale_save_in_progress_close_block_but_keeps_reconcile_block()
-> Result<(), String> {
    let gate = Gate::new();
    let (mut ok, _fake) = start_save_new_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut ok, false)?;
    save_path(&mut ok, VALID_PATH)?;
    ok.press("id:note-save")?;
    ok.wait_for("id:note-save-running")?;
    ok.press_window_close("main")?;
    wait_text(&mut ok, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(ok.window_ids()?.contains(&"main".to_owned()));
    gate.release();
    wait_save_status(&mut ok, SAVED_STATUS)?;
    assert!(!present(&ok, "id:note-close-blocked")?);
    assert_eq!(view_text(&ok, "id:note-save-status"), SAVED_STATUS);

    let gate = Gate::new();
    let (mut unknown, _fake) = start_save_new_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Unconfirmed,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut unknown, false)?;
    save_path(&mut unknown, VALID_PATH)?;
    unknown.press("id:note-save")?;
    unknown.wait_for("id:note-save-running")?;
    unknown.press_window_close("main")?;
    wait_text(&mut unknown, "id:note-close-blocked", CLOSE_PENDING)?;
    gate.release();
    wait_save_error(&mut unknown, UNKNOWN)?;
    assert!(!present(&unknown, "id:note-close-blocked")?);
    unknown.press_window_close("main")?;
    wait_text(&mut unknown, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(unknown.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&unknown, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn closing_background_clean_or_discarded_dirty_tab_keeps_active_save_result() -> Result<(), String>
{
    let (mut clean, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut clean, false)?; // #1
    clean.press("id:command-home")?;
    clean.wait_for("id:page-home")?;
    new_note(&mut clean, false)?; // #2 background clean
    clean.press("id:note-tab-1")?;
    clean.wait_for("id:note-editor")?;
    save_path(&mut clean, VALID_PATH)?;
    clean.press("id:note-save")?;
    wait_save_status(&mut clean, SAVED_STATUS)?;
    clean.press("id:note-tab-close-2")?;
    clean.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    clean.wait_for("id:note-editor")?;
    assert_eq!(view_text(&clean, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&clean, "id:note-save-status"), SAVED_STATUS);
    assert!(!present(&clean, "id:note-save-error")?);
    assert!(present(&clean, "id:note-tab-1")?);

    let (mut dirty, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut dirty, false)?; // #1
    dirty.press("id:command-home")?;
    dirty.wait_for("id:page-home")?;
    new_note(&mut dirty, true)?; // #2 background dirty
    paste_editor(&mut dirty, "dirty")?;
    dirty.press("id:note-tab-1")?;
    dirty.wait_for("id:note-editor")?;
    save_path(&mut dirty, VALID_PATH)?;
    dirty.press("id:note-save")?;
    wait_save_status(&mut dirty, SAVED_STATUS)?;
    dirty.press("id:note-tab-close-2")?;
    dirty.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&dirty, "id:note-close-prompt-title"),
        "Close #2 Untitled MDX? Unsaved changes will be lost when this tab closes."
    );
    dirty.press("id:note-close-discard")?;
    dirty.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    dirty.wait_for("id:note-editor")?;
    assert_eq!(view_text(&dirty, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&dirty, "id:note-save-status"), SAVED_STATUS);
    assert!(!present(&dirty, "id:note-save-error")?);
    assert!(present(&dirty, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn closing_active_saved_tab_clears_result_before_home_or_next_tab() -> Result<(), String> {
    let (mut home, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut home, false)?;
    save_path(&mut home, VALID_PATH)?;
    home.press("id:note-save")?;
    wait_save_status(&mut home, SAVED_STATUS)?;
    home.press("id:note-tab-close-1")?;
    home.wait_for("id:page-home")?;
    assert!(!present(&home, "id:note-save-status")?);
    assert!(!present(&home, "id:note-save-error")?);

    let (mut next, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut next, false)?; // #1
    next.press("id:command-home")?;
    next.wait_for("id:page-home")?;
    new_note(&mut next, false)?; // #2
    next.press("id:note-tab-1")?;
    next.wait_for("id:note-editor")?;
    save_path(&mut next, VALID_PATH)?;
    next.press("id:note-save")?;
    wait_save_status(&mut next, SAVED_STATUS)?;
    next.press("id:note-tab-close-1")?;
    next.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    next.wait_for("id:note-editor")?;
    assert_eq!(view_text(&next, "id:note-doc-title"), "Untitled MD");
    assert!(!present(&next, "id:note-save-status")?);
    assert!(!present(&next, "id:note-save-error")?);
    Ok(())
}
