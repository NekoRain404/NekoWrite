use super::*;
use nekooffice_platform::{ExistingFileCheckOutcome, SelectedFileWriteOutcome};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn dirty_ctrl_w_prompt_repeat_cancel_discard_edit_changed_and_ime_hold() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    ctrl_w(&mut app)?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(view_text(&app, "id:note-close-prompt"), PROMPT_TITLE);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), PROMPT_TITLE);
    assert_eq!(view_text(&app, "id:note-close-save"), "Save (disabled)");
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        CLOSE_SAVE_REASON
    );
    assert_eq!(view_text(&app, "id:note-close-save-copy"), "Save a copy…");
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);

    // Repeated Ctrl+W never replaces the live prompt with a new token: a
    // token replacement would remount the keyed prompt (Create/Delete).
    let structural = Arc::new(AtomicUsize::new(0));
    let sink = Arc::clone(&structural);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if matches!(
                item,
                nsh_core::MountItem::Create { .. } | nsh_core::MountItem::Delete { .. }
            ) {
                sink.fetch_add(1, Ordering::SeqCst);
            }
        }
    });
    ctrl_w(&mut app)?;
    ctrl_w(&mut app)?;
    assert_eq!(
        structural.load(Ordering::SeqCst),
        0,
        "repeated Ctrl+W must not remount the live prompt"
    );
    assert_eq!(view_text(&app, "id:note-close-prompt"), PROMPT_TITLE);
    assert!(present(&app, "id:note-tab-1")?);
    app.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut app)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), CANCELLED);
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    ctrl_w(&mut app)?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    wait_prompt_gone(&mut app)?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), TAB_CLOSED);
    assert!(window_alive(&mut app)?);

    let mut edited = start_headless()?;
    new_note(&mut edited, false)?;
    paste(&mut edited, "draft")?;
    let before = view_text(&edited, "id:note-revision");
    ctrl_w(&mut edited)?;
    edited.wait_for("id:note-close-prompt")?;
    edited.type_text("id:note-editor", "!")?;
    assert_ne!(view_text(&edited, "id:note-revision"), before);
    assert!(present(&edited, "id:note-close-prompt")?);
    edited.press("id:note-close-discard")?;
    wait_prompt_gone(&mut edited)?;
    wait_text(&mut edited, "id:note-close-blocked", CHANGED)?;
    assert!(present(&edited, "id:note-tab-1")?);
    assert_eq!(editor_text(&edited), "draft!");
    assert_eq!(view_text(&edited, "id:note-dirty-status"), DIRTY);
    assert!(!present(&edited, "id:page-home")?);

    let mut ime = start_headless()?;
    new_note(&mut ime, false)?;
    paste(&mut ime, "base")?;
    let revision = view_text(&ime, "id:note-revision");
    ctrl_w(&mut ime)?;
    ime.wait_for("id:note-close-prompt")?;
    ime.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&ime, "id:note-dirty-status"), COMPOSING);
    ime.press("id:note-close-discard")?;
    wait_prompt_gone(&mut ime)?;
    wait_text(&mut ime, "id:note-close-blocked", IME_PENDING)?;
    assert_eq!(view_text(&ime, "id:bootstrap-status"), IME_PENDING);
    assert!(present(&ime, "id:note-tab-1")?);
    assert_eq!(editor_text(&ime), "base");
    assert_eq!(memory_source(&ime), "base");
    assert_eq!(view_text(&ime, "id:note-revision"), revision);
    assert_eq!(view_text(&ime, "id:note-dirty-status"), COMPOSING);
    ime.compose("id:note-editor", "")?;
    assert_eq!(view_text(&ime, "id:note-dirty-status"), DIRTY);
    ctrl_w(&mut ime)?;
    ime.wait_for("id:note-close-prompt")?;
    ime.press("id:note-close-discard")?;
    wait_prompt_gone(&mut ime)?;
    ime.wait_for("id:page-home")?;
    assert_eq!(view_text(&ime, "id:bootstrap-status"), TAB_CLOSED);
    Ok(())
}

#[test]
fn ime_pending_blocks_ctrl_w_on_clean_and_preserves_existing_save_error() -> Result<(), String> {
    let mut clean = start_headless()?;
    new_note(&mut clean, false)?;
    clean.compose("id:note-editor", "ni")?;
    ctrl_w(&mut clean)?;
    wait_text(&mut clean, "id:note-close-blocked", IME_PENDING)?;
    assert_eq!(view_text(&clean, "id:bootstrap-status"), IME_PENDING);
    assert!(present(&clean, "id:note-tab-1")?);
    assert_eq!(view_text(&clean, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&clean, "id:note-revision"), "Revision 0");
    assert_eq!(editor_text(&clean), "");
    clean.compose("id:note-editor", "")?;
    assert_eq!(view_text(&clean, "id:note-dirty-status"), CLEAN);
    ctrl_w(&mut clean)?;
    clean.wait_for("id:page-home")?;
    assert_eq!(view_text(&clean, "id:bootstrap-status"), TAB_CLOSED);

    let (mut app, _fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    ctrl_w(&mut app)?;
    wait_text(&mut app, "id:note-close-blocked", IME_PENDING)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.compose("id:note-editor", "")?;
    ctrl_w(&mut app)?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    app.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    assert_eq!(editor_text(&app), "one");
    Ok(())
}

#[test]
fn reconciling_blocks_ctrl_w_and_rename_is_cancelled_like_the_button() -> Result<(), String> {
    let (mut app, fake) =
        crate::save_new::start_save_new_app(vec![crate::save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Unconfirmed,
        )])?;
    new_note(&mut app, false)?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        crate::save_new::RECONCILING
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD ?");
    ctrl_w(&mut app)?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD ?");
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        crate::save_new::REASON_RECONCILING
    );
    assert_eq!(fake.call_count(), 1);
    assert!(window_alive(&mut app)?);

    let mut dirty = start_headless()?;
    new_note(&mut dirty, false)?;
    paste(&mut dirty, "body")?;
    begin_rename(&mut dirty, "Uncommitted")?;
    ctrl_w(&mut dirty)?;
    dirty.wait_for("id:note-close-prompt")?;
    assert!(!present(&dirty, "id:note-rename-input")?);
    assert_eq!(
        view_text(&dirty, "id:note-close-prompt-title"),
        PROMPT_TITLE
    );
    dirty.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut dirty)?;
    assert!(!present(&dirty, "id:note-rename-input")?);
    assert_eq!(view_text(&dirty, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&dirty, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(editor_text(&dirty), "body");

    let mut clean = start_headless()?;
    new_note(&mut clean, false)?;
    begin_rename(&mut clean, "Uncommitted")?;
    ctrl_w(&mut clean)?;
    clean.wait_for("id:page-home")?;
    assert!(!present(&clean, "id:note-tab-1")?);
    assert!(!present(&clean, "id:note-close-prompt")?);
    assert_eq!(view_text(&clean, "id:bootstrap-status"), TAB_CLOSED);
    Ok(())
}

#[test]
fn save_dialog_worker_and_checking_block_ctrl_w_and_settle_late_results() -> Result<(), String> {
    let gate = crate::save_copy::Gate::new();
    let (mut running, fake) =
        crate::save_new::start_save_new_app(vec![crate::save_copy::PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        }])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut running, false)?;
    paste(&mut running, "draft")?;
    let revision = view_text(&running, "id:note-revision");
    crate::save_new::save_path(&mut running, crate::save_copy::VALID_PATH)?;
    running.press("id:note-save")?;
    running.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_w(&mut running)?;
    wait_text(&mut running, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(!present(&running, "id:note-close-prompt")?);
    assert!(present(&running, "id:note-tab-1")?);
    assert_eq!(editor_text(&running), "draft");
    assert_eq!(view_text(&running, "id:note-revision"), revision);
    assert!(present(&running, "id:note-save-running")?);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert!(window_alive(&mut running)?);
    gate.release();
    crate::save_new::wait_save_status(&mut running, crate::save_new::SAVED_STATUS)?;
    assert!(!present(&running, "id:note-close-blocked")?);
    ctrl_w(&mut running)?;
    running.wait_for("id:page-home")?;
    assert!(!present(&running, "id:note-tab-1")?);
    assert!(!present(&running, "id:note-save-status")?);
    assert_eq!(view_text(&running, "id:bootstrap-status"), TAB_CLOSED);

    let gate = crate::save_copy::Gate::new();
    let (mut checking, _selected, existing) = crate::save_existing::start_bound_dirty_app(vec![
        crate::save_existing::ExistingStep::Blocked {
            gate: gate.clone(),
            outcome: ExistingFileCheckOutcome::Changed,
        },
    ])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    checking.press("id:note-save")?;
    checking.wait_for("id:note-save-running")?;
    assert!(existing.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(
        view_text(&checking, "id:note-save-running"),
        crate::save_existing::CHECKING
    );
    ctrl_w(&mut checking)?;
    wait_text(&mut checking, "id:note-close-blocked", CLOSE_PENDING)?;
    assert!(!present(&checking, "id:note-close-prompt")?);
    assert!(present(&checking, "id:note-tab-1")?);
    assert_eq!(editor_text(&checking), "changed");
    assert_eq!(
        view_text(&checking, "id:note-dirty-status"),
        crate::save_existing::BOUND_DIRTY
    );
    assert!(!existing.calls()[0].cancel.is_cancelled());
    gate.release();
    crate::save_existing::wait_save_error(&mut checking, crate::save_existing::BOUND_SAVE_CHANGED)?;
    assert!(!present(&checking, "id:note-close-blocked")?);
    ctrl_w(&mut checking)?;
    checking.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&checking, "id:note-close-save-reason"),
        crate::save_new::CLOSE_BOUND_REASON
    );
    assert_eq!(
        view_text(&checking, "id:note-save-error"),
        crate::save_existing::BOUND_SAVE_CHANGED
    );
    checking.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut checking)?;
    assert_eq!(
        view_text(&checking, "id:note-save-error"),
        crate::save_existing::BOUND_SAVE_CHANGED
    );
    Ok(())
}

#[test]
fn public_headless_auto_answer_boundary_keeps_dialog_pending_in_private_probe() -> Result<(), String>
{
    let (mut app, _fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    // Headless answers SaveDialog inside the save step, so there is no held
    // DialogPending frame for a second public input step. The key path while
    // DialogPending (blocked gate + late dialog invalidation) is locked by the
    // private Headless probe in
    // `note::note_window::tests::dialog_pending_private_probe_key_path_blocks_and_late_answer_invalidates`.
    assert!(!present(&app, "id:note-save-pending")?);
    assert_eq!(app.screen().file_requests().len(), 1);
    Ok(())
}

#[test]
fn save_copy_pending_cancels_and_recovers_lease_for_clean_and_dirty_tabs() -> Result<(), String> {
    let gate = crate::save_copy::Gate::new();
    let (mut clean, fake) = crate::save_copy::fake_app(vec![
        crate::save_copy::PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        crate::save_copy::PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut clean, false)?;
    crate::save_copy::save_to(&mut clean, crate::save_copy::VALID_PATH)?;
    clean.press("id:note-save-copy")?;
    clean.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_w(&mut clean)?;
    clean.wait_for("id:page-home")?;
    assert!(!present(&clean, "id:note-tab-1")?);
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!present(&clean, "id:note-save-copy-running")?);
    assert!(!present(&clean, "id:note-save-copy-status")?);
    assert!(!present(&clean, "id:note-save-copy-error")?);
    assert!(window_alive(&mut clean)?);
    gate.release();
    clean.wait(Duration::from_millis(80))?;
    assert_eq!(fake.call_count(), 1);
    assert!(!present(&clean, "id:note-save-copy-status")?);
    assert!(!present(&clean, "id:note-save-copy-error")?);
    new_note(&mut clean, false)?;
    crate::save_copy::save_to(&mut clean, crate::save_copy::VALID_PATH)?;
    clean.press("id:note-save-copy")?;
    crate::save_copy::wait_status(&mut clean, crate::save_copy::SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);

    let gate = crate::save_copy::Gate::new();
    let (mut dirty, fake) = crate::save_copy::fake_app(vec![
        crate::save_copy::PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        },
        crate::save_copy::PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut dirty, false)?;
    paste(&mut dirty, "draft")?;
    crate::save_copy::save_to(&mut dirty, crate::save_copy::VALID_PATH)?;
    dirty.press("id:note-save-copy")?;
    dirty.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_w(&mut dirty)?;
    dirty.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&dirty, "id:note-close-prompt-title"),
        PROMPT_TITLE
    );
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!present(&dirty, "id:note-save-copy-running")?);
    dirty.press("id:note-close-cancel")?;
    wait_prompt_gone(&mut dirty)?;
    assert_eq!(view_text(&dirty, "id:bootstrap-status"), CANCELLED);
    assert_eq!(editor_text(&dirty), "draft");
    gate.release();
    dirty.wait(Duration::from_millis(80))?;
    assert_eq!(fake.call_count(), 1);
    assert!(!present(&dirty, "id:note-save-copy-status")?);
    assert!(!present(&dirty, "id:note-save-copy-error")?);
    crate::save_copy::save_to(&mut dirty, crate::save_copy::VALID_PATH)?;
    dirty.press("id:note-save-copy")?;
    crate::save_copy::wait_status(&mut dirty, crate::save_copy::SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);
    assert_eq!(fake.calls()[1].bytes, b"draft");
    assert_eq!(editor_text(&dirty), "draft");
    Ok(())
}
