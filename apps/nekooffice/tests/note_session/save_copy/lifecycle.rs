use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::MountItem;

const BUSY: &str = "Another copy operation is still finishing; no file was written.";
const CANCELLED_PREPUBLISH: &str =
    "Saving the copy was cancelled before the file was published; no new file was created.";
const TARGET_EXISTS: &str = "The selected file already exists; nothing was overwritten.";

fn press_copy_until_result(app: &mut Headless) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.press("id:note-save-copy")?;
        if present(app, "id:note-save-copy-status")? || present(app, "id:note-save-copy-error")? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for save-copy result; texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn blocked_worker_invalidated_by_tab_switch_goes_busy_until_release_then_recovers()
-> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![
        PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // tab 1 MD
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // tab 2 MDX active
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert!(!app.screen().enabled("id:note-save-copy")?);
    let requests_before = app.screen().file_requests().len();
    let _ = app.press("id:note-save-copy");
    assert_eq!(fake.call_count(), 1, "repeat click starts no second worker");
    assert_eq!(app.screen().file_requests().len(), requests_before);

    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert!(fake.calls()[0].cancel.is_cancelled());
    for selector in [
        "id:note-save-copy-pending",
        "id:note-save-copy-running",
        "id:note-save-copy-status",
        "id:note-save-copy-error",
    ] {
        assert!(!present(&app, selector)?, "{selector} after invalidation");
    }

    app.press("id:note-save-copy")?;
    wait_error(&mut app, BUSY)?;
    assert_eq!(fake.call_count(), 1, "busy click writes nothing");
    assert_eq!(
        app.screen().file_requests().len(),
        requests_before,
        "busy click opens no dialog"
    );

    gate.release();
    press_copy_until_result(&mut app)?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);
    assert_eq!(app.screen().file_requests().len(), requests_before + 1);
    Ok(())
}

#[test]
fn navigation_and_check_panel_invalidate_and_drop_late_worker_result() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    let requests = app.screen().file_requests().len();
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    gate.release();
    app.settle();
    assert!(present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:note-save-copy-running")?);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    assert_eq!(app.screen().file_requests().len(), requests);

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    Ok(())
}

#[test]
fn closing_a_tab_or_prompt_invalidates_and_drops_late_copy_result() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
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
    for selector in [
        "id:note-save-copy-pending",
        "id:note-save-copy-running",
        "id:note-save-copy-status",
        "id:note-save-copy-error",
    ] {
        assert!(!present(&app, selector)?, "{selector} with prompt");
    }
    gate.release();
    app.settle();
    assert!(present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn window_close_prompt_invalidates_and_drops_late_copy_result() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));

    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!present(&app, "id:note-save-copy-running")?);
    gate.release();
    app.settle();
    assert!(present(&app, "id:note-close-prompt")?);
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(editor_text(&app), "draft");
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    Ok(())
}

#[test]
fn feedback_clears_on_next_begin_navigation_new_and_success() -> Result<(), String> {
    let (mut app, _fake) = fake_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_error(&mut app, TARGET_EXISTS)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);

    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    Ok(())
}

#[test]
fn dialog_pending_text_is_rendered_before_immediate_cancel_answer() -> Result<(), String> {
    let (mut app, _fake) = fake_app(Vec::new())?;
    new_note(&mut app, false)?;
    app.on_pick_save_path(None)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if let MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    app.press("id:note-save-copy")?;
    wait_status(&mut app, CANCEL_STATUS)?;
    let seen = seen.lock().expect("observe");
    assert!(
        seen.iter().any(|text| text.contains(PENDING_TEXT)),
        "pending selector text should be rendered before the answer: {seen:?}"
    );
    Ok(())
}

#[test]
fn blocked_worker_cancelled_outcome_maps_to_prepublish_error_when_still_current()
-> Result<(), String> {
    // Not a user-cancel button path: release the gate without invalidation so
    // the port's Cancelled outcome is the active worker's terminal result.
    let gate = Gate::new();
    let (mut app, _fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Cancelled,
    }])?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    gate.release();
    wait_error(&mut app, CANCELLED_PREPUBLISH)?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    Ok(())
}

#[test]
fn ime_started_while_worker_runs_still_reports_the_real_created_outcome() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));

    app.compose("id:note-editor", "ni")?;
    assert!(present(&app, "id:note-save-copy-running")?);
    assert!(!present(&app, "id:note-save-copy-error")?);

    gate.release();
    wait_status(&mut app, SUCCESS_TEXT)?;
    assert!(!present(&app, "id:note-save-copy-error")?);
    assert_eq!(fake.call_count(), 1);
    app.compose("id:note-editor", "")?;
    Ok(())
}

#[test]
fn clean_window_close_starts_by_invalidating_and_closing_directly() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.press_window_close("main")?;
    wait_until(
        &mut app,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "clean window to close while copy worker is blocked",
    )?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!app.window_ids()?.contains(&"main".to_owned()));
    assert!(app.quit());
    gate.release();
    app.settle();
    assert!(!app.window_ids()?.contains(&"main".to_owned()));
    Ok(())
}
