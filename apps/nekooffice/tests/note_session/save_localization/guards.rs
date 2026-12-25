use super::*;
use std::time::Duration;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};
use nekooffice_platform::SelectedFileWriteOutcome;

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
    switch_to(tag, app, "en")?;
    Ok(())
}

#[test]
fn ime_reason_and_close_block_switch_live_without_body_change() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    paste(&mut app, "base")?;
    app.compose("id:note-editor", "ni")?;
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "Finish (Enter) or cancel (Esc) the input method composition first."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-reason",
        MessageId::NoteInputPending,
    )?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.compose("id:note-editor", "ni")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:note-close-blocked")?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-blocked",
        MessageId::NoteInputPending,
    )?;
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(fake.call_count(), 0);
    Ok(())
}

#[test]
fn prompt_disables_save_controls_and_reason_switches_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    open_dirty_prompt(&mut app, "draft")?;
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "Save is unavailable while a close prompt is open."
    );
    assert!(!app.screen().enabled("id:note-save")?);
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-reason",
        MessageId::NoteSaveReasonPrompt,
    )?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn ticket_exhaustion_switches_live_with_zero_calls() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_locale_app(mutable_port(&tag, &calls), Vec::new(), Some(u64::MAX))?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        "Could not start saving because the in-memory ticket is exhausted; no file was written.",
    )?;
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-error",
        MessageId::NoteSaveTicketExhausted,
    )?;
    assert_eq!(fake.call_count(), 0);
    Ok(())
}

#[test]
fn copy_pending_and_lease_busy_reasons_switch_live() -> Result<(), String> {
    let (tag, calls) = mutable();
    let gate = Gate::new();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![
            PortStep::Blocked {
                gate: gate.clone(),
                outcome: SelectedFileWriteOutcome::Created,
            },
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
        ],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "Save is unavailable while another file operation is in progress."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-reason",
        MessageId::NoteSaveReasonCopyPending,
    )?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "Another file operation is still finishing; try again after it returns."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-save-reason",
        MessageId::NoteSaveReasonLeaseBusy,
    )?;
    gate.release();
    app.settle();
    wait_until(
        &mut app,
        |app| app.screen().enabled("id:note-save").unwrap_or(false),
        "save lease released",
    )?;
    Ok(())
}

#[test]
fn in_flight_and_reconcile_close_blocks_switch_live() -> Result<(), String> {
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
    paste(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-blocked")?;
    assert_eq!(
        view_text(&app, "id:note-close-blocked"),
        "Close cannot complete while a save is in progress; wait for the save to finish."
    );
    assert_call_live(
        &mut app,
        &tag,
        "id:note-close-blocked",
        MessageId::NoteCloseBlockedSaveInFlight,
    )?;
    assert!(!present(&app, "id:note-close-prompt")?);
    gate.release();
    drop(release);
    wait_text(
        &mut app,
        "id:note-save-status",
        &localized("en", MessageId::NoteSaveSaved),
    )?;
    assert!(!present(&app, "id:note-close-blocked")?);

    let (tag, calls) = mutable();
    let (mut reconcile, _) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Unconfirmed)],
    )?;
    new_note(&mut reconcile, false)?;
    paste(&mut reconcile, "one")?;
    save_to(&mut reconcile, VALID_PATH)?;
    reconcile.press("id:note-save")?;
    wait_save_error(
        &mut reconcile,
        "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.",
    )?;
    reconcile.press("id:note-tab-close-1")?;
    reconcile.wait_for("id:note-close-blocked")?;
    assert_call_live(
        &mut reconcile,
        &tag,
        "id:note-close-blocked",
        MessageId::NoteCloseBlockedReconcile,
    )?;
    assert!(!present(&reconcile, "id:note-close-prompt")?);
    assert!(present(&reconcile, "id:note-tab-1")?);
    Ok(())
}

fn assert_call_live(
    app: &mut Headless,
    tag: &Arc<Mutex<String>>,
    selector: &str,
    id: MessageId,
) -> Result<(), String> {
    assert_live_text(app, tag, selector, id)
}
