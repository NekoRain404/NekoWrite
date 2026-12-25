use super::*;
use std::time::Duration;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::MountItem;

fn localized(locale: &str, id: MessageId) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve")
        .render(&Message::new(id))
        .expect("render")
}

fn assert_live_text(
    app: &mut Headless,
    tag: &Arc<Mutex<String>>,
    selector: &str,
    id: MessageId,
) -> Result<(), String> {
    for locale in ["zh-CN", "ja", "es"] {
        switch_to(tag, app, locale)?;
        wait_text(app, selector, &localized(locale, id))?;
    }
    Ok(())
}

#[test]
fn save_button_reason_and_saved_status_switch_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
    )?;
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert_eq!(acc_name(&app, "id:note-save")?, "Save…");
    let revision = view_text(&app, "id:note-revision");
    for locale in ["zh-CN", "ja", "es"] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save",
            &localized(locale, MessageId::NoteSaveAction),
        )?;
        assert_eq!(
            acc_name(&app, "id:note-save")?,
            localized(locale, MessageId::NoteSaveAction)
        );
        wait_text(
            &mut app,
            "id:note-revision",
            &localized_revision(locale, "0"),
        )?;
    }
    switch_to(&tag, &mut app, "en")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, "Saved to the selected file.")?;
    assert_eq!(
        view_text(&app, "id:note-save-status"),
        "Saved to the selected file."
    );
    assert_eq!(fake.call_count(), 1);
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "No unsaved changes."
    );
    for locale in ["zh-CN", "ja", "es"] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-status",
            &localized(locale, MessageId::NoteSaveSaved),
        )?;
        wait_text(
            &mut app,
            "id:note-save",
            &localized(locale, MessageId::NoteCloseSaveDisabled),
        )?;
        wait_text(
            &mut app,
            "id:note-save-reason",
            &localized(locale, MessageId::NoteSaveReasonClean),
        )?;
        wait_text(
            &mut app,
            "id:note-revision",
            &localized_revision(locale, "0"),
        )?;
    }
    assert_eq!(revision, "Revision 0");
    Ok(())
}

fn localized_revision(locale: &str, revision: &str) -> String {
    builtin_catalogs()
        .unwrap()
        .resolve(&LanguageTag::parse(locale).unwrap())
        .unwrap()
        .render(&Message::with_text(
            MessageId::NoteRevision,
            "revision",
            revision.to_owned(),
        ))
        .unwrap()
}

#[test]
fn running_and_pending_initial_render_follow_locale() -> Result<(), String> {
    let (tag, calls) = mutable();
    let gate = Gate::new();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        }],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:note-save-running"), "Saving…");
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "A save is already in progress."
    );
    for locale in ["zh-CN", "ja", "es"] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:note-save-running",
            &localized(locale, MessageId::NoteSaveRunning),
        )?;
        wait_text(
            &mut app,
            "id:note-save-reason",
            &localized(locale, MessageId::NoteSaveReasonSavePending),
        )?;
    }
    gate.release();
    wait_text(
        &mut app,
        "id:note-save-status",
        &localized("es", MessageId::NoteSaveSaved),
    )?;
    assert_eq!(fake.call_count(), 1);

    let (mut pending, _) = start_locale_app(Arc::new(FixedLocale("ja")), Vec::new(), None)?;
    new_note(&mut pending, false)?;
    pending.on_pick_save_path(None)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    pending.observe(move |_step, batch| {
        for item in &batch.items {
            if let MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    pending.press("id:note-save")?;
    pending.wait_for("id:note-save-status")?;
    wait_text(
        &mut pending,
        "id:note-save-status",
        &localized("ja", MessageId::NoteSaveCancelled),
    )?;
    let expected = localized("ja", MessageId::NoteSavePending);
    assert!(
        seen.lock()
            .expect("observe")
            .iter()
            .any(|text| text.contains(&expected)),
        "pending selector should render ja text before the answer: {seen:?}"
    );
    Ok(())
}

#[test]
fn dialog_cancel_target_exists_and_unknown_switch_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![
            PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
            PortStep::Immediate(SelectedFileWriteOutcome::Unconfirmed),
        ],
    )?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    app.on_pick_save_path(None)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, "Save cancelled; no file was written.")?;
    assert_eq!(fake.call_count(), 0);
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-status",
        MessageId::NoteSaveCancelled,
    )?;
    switch_to(&tag, &mut app, "en")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        "The selected file already exists; nothing was overwritten.",
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-error",
        MessageId::NoteCopyTargetExists,
    )?;
    assert_eq!(fake.call_count(), 1);
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    assert!(fake.wait_calls(2, Duration::from_secs(5)));
    wait_save_error(
        &mut app,
        "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.",
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-error",
        MessageId::NoteSaveUnknown,
    )?;
    Ok(())
}

fn assert_call_live(
    app: &mut Headless,
    tag: &Arc<Mutex<String>>,
    selector: &str,
    id: MessageId,
) -> Result<(), String> {
    assert_live_text(app, tag, selector, id)?;
    switch_to(tag, app, "en")?;
    Ok(())
}

#[test]
fn history_warning_bound_save_switches_live() -> Result<(), String> {
    use crate::history_fixture::FakeHistory;
    use crate::save_existing::{
        ExistingStep, FakeExistingPort, FakeReplacePort, ReplaceStep, fresh_baseline,
    };
    use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome;
    use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
    use nekooffice_platform::{ExistingFileCheckPort, SelectedFilePort};
    use std::sync::Arc;

    let (tag, calls) = mutable();
    let history = Arc::new(FakeHistory::default_success());
    history
        .push_confirm(nekooffice_platform::save_history::HistoryConfirmOutcome::PendingReconcile);
    let selected = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let existing = FakeExistingPort::new(vec![ExistingStep::Immediate(
        nekooffice_platform::ExistingFileCheckOutcome::MatchesBaseline,
    )]);
    let replace = FakeReplacePort::new(vec![ReplaceStep::Immediate(
        ExistingFileReplaceOutcome::Replaced {
            baseline: fresh_baseline("note-save-warning"),
        },
    )]);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let selected_port: Arc<dyn SelectedFilePort> = Arc::new(selected);
    let existing_port: Arc<dyn ExistingFileCheckPort> = Arc::new(existing);
    let replace_port: Arc<dyn ExistingFileReplacePort> = Arc::new(replace);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected_port)
        .with_existing_file_port(existing_port)
        .with_existing_file_replace_port(replace_port)
        .with_history_access(history);
    let mut app = start_with_props_locale(props, mutable_port(&tag, &calls))?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, "Saved to the selected file.")?;
    paste(&mut app, "changed")?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-history-warning")?;
    wait_text(
        &mut app,
        "id:note-save-history-warning",
        "The file was replaced, but the previous version could not be confirmed in history yet. It is retained for reconciliation and is not shown as a confirmed backup.",
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-history-warning",
        MessageId::NoteReplaceHistoryPendingWarning,
    )?;
    Ok(())
}

#[test]
fn close_prompt_reason_and_changed_block_switch_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
    )?;
    open_dirty_prompt(&mut app, "draft")?;
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-save-reason",
        MessageId::NoteCloseSaveReasonTargetless,
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, "Saved to the selected file.")?;
    paste(&mut app, "changed")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        "Saving changes to an existing file is not available from the close prompt; use Save a copy."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-save-reason",
        MessageId::NoteCloseSaveReasonBound,
    )?;
    app.type_text("id:note-editor", "!")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:note-close-blocked")?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-blocked",
        MessageId::NoteCloseBlockedChanged,
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn window_close_prompt_reason_switches_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-save-reason",
        MessageId::NoteCloseSaveReasonTargetless,
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    Ok(())
}

#[test]
fn still_dirty_and_worker_panic_switch_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let gate = Gate::new();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        }],
    )?;
    let release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    paste(&mut app, "edited")?;
    drop(release);
    wait_save_status(&mut app, &localized("en", MessageId::NoteSaveStillDirty))?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-status",
        MessageId::NoteSaveStillDirty,
    )?;
    assert_eq!(fake.call_count(), 1);

    let (tag, calls) = mutable();
    let (mut panicked, fake) = start_mutable(&tag, &calls, vec![PortStep::Panic])?;
    new_note(&mut panicked, false)?;
    paste(&mut panicked, "one")?;
    save_to(&mut panicked, VALID_PATH)?;
    panicked.press("id:note-save")?;
    wait_save_error(
        &mut panicked,
        &localized("en", MessageId::NoteSaveWorkerPanic),
    )?;
    assert_call_live(
        &mut panicked,
        &tag,
        "id:note-save-error",
        MessageId::NoteSaveWorkerPanic,
    )?;
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn bound_replace_long_error_switches_live() -> Result<(), String> {
    use crate::history_fixture::FakeHistory;
    use crate::save_existing::{ExistingStep, FakeExistingPort, FakeReplacePort, ReplaceStep};
    use nekooffice_platform::existing_file_replace::{
        ExistingFileReplaceOutcome, ExistingFileReplacePort,
    };
    use nekooffice_platform::{ExistingFileCheckOutcome, ExistingFileCheckPort, SelectedFilePort};
    use std::sync::Arc;

    let (tag, calls) = mutable();
    let history = Arc::new(FakeHistory::default_success());
    let selected = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let existing = FakeExistingPort::new(vec![ExistingStep::Immediate(
        ExistingFileCheckOutcome::MatchesBaseline,
    )]);
    let replace = FakeReplacePort::new(vec![ReplaceStep::Immediate(
        ExistingFileReplaceOutcome::UnsafeMetadata,
    )]);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let selected_port: Arc<dyn SelectedFilePort> = Arc::new(selected);
    let existing_port: Arc<dyn ExistingFileCheckPort> = Arc::new(existing.clone());
    let replace_port: Arc<dyn ExistingFileReplacePort> = Arc::new(replace.clone());
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected_port)
        .with_existing_file_port(existing_port)
        .with_existing_file_replace_port(replace_port)
        .with_history_access(history);
    let mut app = start_with_props_locale(props, mutable_port(&tag, &calls))?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, &localized("en", MessageId::NoteSaveSaved))?;
    paste(&mut app, "changed")?;
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        &localized("en", MessageId::NoteReplaceUnsafeMetadata),
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-error",
        MessageId::NoteReplaceUnsafeMetadata,
    )?;
    assert_eq!(existing.call_count(), 1);
    assert_eq!(replace.call_count(), 1);
    Ok(())
}

#[test]
fn window_recheck_failure_switches_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    paste(&mut app, "dirty")?;
    app.press("id:note-tab-1")?;
    wait_text(&mut app, "id:note-doc-title", "Untitled MD")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    app.type_text("id:note-editor", "late")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:note-close-blocked")?;
    wait_text(
        &mut app,
        "id:note-close-blocked",
        &localized("en", MessageId::NoteCloseBlockedWindowChanged),
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-blocked",
        MessageId::NoteCloseBlockedWindowChanged,
    )?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!app.quit());
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    Ok(())
}
