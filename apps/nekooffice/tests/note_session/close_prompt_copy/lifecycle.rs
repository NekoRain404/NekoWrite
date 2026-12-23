use super::*;
use std::sync::Mutex;

use nekooffice_platform::SelectedFileWriteOutcome;

const TARGET_EXISTS: &str = "The selected file already exists; nothing was overwritten.";

#[test]
fn running_prompt_copy_disables_buttons_and_ignores_repeated_presses() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    pressed_prompt(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(
        view_text(&app, "id:note-close-save-copy-running"),
        RUNNING_TEXT
    );
    assert!(!present(&app, "id:note-close-save-copy-pending")?);
    assert!(!present(&app, "id:note-close-save-copy-status")?);
    assert!(!present(&app, "id:note-close-save-copy-error")?);
    for selector in [
        "id:note-close-save-copy",
        "id:note-close-discard",
        "id:note-close-cancel",
    ] {
        assert!(
            !app.screen().enabled(selector)?,
            "{selector} disabled while running"
        );
        let _ = app.press(selector);
    }
    assert!(present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-close-save-copy-running")?);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), 1);
    assert!(!fake.calls()[0].cancel.is_cancelled());

    gate.release();
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    for selector in [
        "id:note-close-save-copy",
        "id:note-close-discard",
        "id:note-close-cancel",
    ] {
        assert!(app.screen().enabled(selector)?, "{selector} re-enabled");
    }
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), 1);
    Ok(())
}

#[test]
fn modal_operations_while_prompt_copy_runs_keep_context_and_do_not_cancel() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt");
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    let requests = app.screen().file_requests().len();

    let _ = app.press_window_close("main");
    let _ = app.press("id:command-home");
    let _ = app.press("id:command-templates");
    let _ = app.press("id:note-tab-1");
    let _ = app.press("id:note-tab-2");
    let _ = app.press("id:note-tab-close-2");
    let _ = app.press("id:note-tab-close-1");
    let _ = app.press("id:check-data-locations");

    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt"), title);
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes."
    );
    assert!(present(&app, "id:note-close-save-copy-running")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert!(app.window_ids()?.contains(&"main".to_owned()));

    gate.release();
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert!(present(&app, "id:note-close-prompt")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "two");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX •");
    Ok(())
}

#[test]
fn dialog_pending_prompt_selector_is_rendered_before_cancel_answer() -> Result<(), String> {
    let (mut app, _fake) = fake_app(Vec::new())?;
    pressed_prompt(&mut app, "draft")?;
    app.on_pick_save_path(None)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, CANCEL_STATUS)?;
    let seen = seen.lock().expect("observe");
    assert!(
        seen.iter().any(|text| text.contains(PENDING_TEXT)),
        "prompt pending text should be rendered before the answer: {seen:?}"
    );
    assert!(present(&app, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn active_and_prompt_copy_alternate_with_monotonic_open_ticket() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);

    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    wait_status(&mut app, SUCCESS_TEXT)?;
    let attempts: Vec<u64> = fake.calls().iter().map(|call| call.attempt).collect();
    assert_eq!(attempts, vec![1, 2, 3]);
    assert_eq!(app.screen().file_requests().len(), 3);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn new_prompt_does_not_inherit_old_prompt_error_and_starts_clean() -> Result<(), String> {
    let (mut app, fake) = fake_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?; // #1 MD
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?; // #2 MDX active
    paste(&mut app, "two")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_error(&mut app, TARGET_EXISTS)?;
    assert!(present(&app, "id:note-close-prompt")?);

    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "Close window with unsaved changes in #2 Untitled MDX?",
    )?;
    for selector in [
        "id:note-close-save-copy-pending",
        "id:note-close-save-copy-running",
        "id:note-close-save-copy-status",
        "id:note-close-save-copy-error",
    ] {
        assert!(!present(&app, selector)?, "{selector} must not leak");
    }
    save_to(&mut app, VALID_MDX_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_WINDOW_SUCCESS)?;
    assert_eq!(fake.call_count(), 2);
    assert_eq!(fake.calls()[0].bytes, b"one");
    assert_eq!(fake.calls()[1].bytes, b"two");
    Ok(())
}

#[test]
fn target_ime_started_while_prompt_worker_runs_still_reports_created() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    pressed_prompt(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.compose("id:note-editor", "ni")?;
    assert!(present(&app, "id:note-close-save-copy-running")?);
    assert!(!present(&app, "id:note-close-save-copy-error")?);
    gate.release();
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    assert_eq!(fake.call_count(), 1);
    app.compose("id:note-editor", "")?;
    Ok(())
}

#[test]
fn single_prompt_result_feedback_clears_on_cancel_and_reopen() -> Result<(), String> {
    let (mut app, _fake) = fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    pressed_prompt(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    wait_prompt_status(&mut app, PROMPT_SINGLE_SUCCESS)?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-save-copy-status")?);
    assert!(!present(&app, "id:note-save-copy-error")?);
    assert!(present(&app, "id:note-save-copy")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    for selector in [
        "id:note-close-save-copy-pending",
        "id:note-close-save-copy-running",
        "id:note-close-save-copy-status",
        "id:note-close-save-copy-error",
    ] {
        assert!(!present(&app, selector)?, "{selector} must be clear");
    }
    Ok(())
}
