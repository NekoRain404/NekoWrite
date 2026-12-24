use super::support::*;
use super::{begin_confirm_move, open_note, start_root_app};

#[test]
fn damaged_journal_lists_needs_attention_after_restart_and_preserves_payload() -> Result<(), String>
{
    let (mut app, base) = start_root_app("recover-corrupt", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    let id = only_entry_id(&base);
    let entry = root_path(&base).join("trash/v1/entries").join(&id);
    let payload = entry.join("payload");
    drop(app);

    // Add a damaged middle line followed by another line so it is not a torn tail.
    let mut journal = std::fs::read(entry.join("journal")).map_err(|error| error.to_string())?;
    journal.extend_from_slice(b"{\"seq\":99,\"record\":not-json,\"checksum\":\"00\"}\n");
    journal.extend_from_slice(
        b"{\"seq\":100,\"record\":{\"kind\":\"Retired\"},\"checksum\":\"00\"}\n",
    );
    std::fs::write(entry.join("journal"), &journal).map_err(|error| error.to_string())?;
    std::fs::set_permissions(
        entry.join("journal"),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .map_err(|error| error.to_string())?;

    let mut restarted = start_app(&base, None, fake_history())?;
    authorize_existing_root(&mut restarted)?;
    open_trash_panel(&mut restarted)?;
    restarted.wait_for(&format!("id:trash-row-{id}"))?;
    wait_text(
        &mut restarted,
        &format!("id:trash-attention-{id}"),
        "Needs attention: The recycle bin entry journal is damaged or unreadable.",
    )?;
    assert!(
        !restarted
            .screen()
            .enabled(&format!("id:trash-restore-{id}"))?
    );
    assert!(
        !restarted
            .screen()
            .enabled(&format!("id:trash-delete-{id}"))?
    );
    assert_eq!(std::fs::read(&payload).unwrap(), b"hello");
    assert!(!path.exists());
    Ok(())
}

#[test]
fn panel_open_recovers_and_restores_a_previously_crashed_unknown_move() -> Result<(), String> {
    use std::sync::Arc;

    // First run leaves the move in a checking state while the worker is still
    // blocked; dropping the app simulates closing during unknown reconciliation.
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownAfterReal));
    let gate = Gate::new();
    provider.block_first_recover(gate.clone());
    let (mut app, base) = start_root_app("recover-after-unknown", Some(provider))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_until(
        &mut app,
        |app| has_text(app, "Checking whether “note.md” was moved…"),
        "checking state before close",
    )?;
    assert!(!path.exists());
    let id = only_entry_id(&base);
    gate.release();
    drop(app);

    let mut restarted = start_app(&base, None, fake_history())?;
    authorize_existing_root(&mut restarted)?;
    open_trash_panel(&mut restarted)?;
    restarted.wait_for(&format!("id:trash-row-{id}"))?;
    restarted.press(&format!("id:trash-restore-{id}"))?;
    wait_until(
        &mut restarted,
        |app| has_text(app, "Restored “note.md” to its original location."),
        "restored after unknown move restart",
    )?;
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    Ok(())
}
