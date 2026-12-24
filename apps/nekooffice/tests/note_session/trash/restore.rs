use std::sync::Arc;

use nekooffice_platform::trash::{TrashListOutcome, TrashRefusal, TrashRestoreOutcome, TrashState};

use super::support::*;
use super::{begin_confirm_move, open_note, start_root_app};

#[test]
fn real_move_restore_survives_restart_and_reopens_original_bytes() -> Result<(), String> {
    let (mut app, base) = start_root_app("restore-restart", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(!path.exists());
    let id = only_entry_id(&base);
    drop(app);

    let mut restarted = start_app(&base, None, fake_history())?;
    authorize_existing_root(&mut restarted)?;
    open_trash_panel(&mut restarted)?;
    restarted.wait_for(&format!("id:trash-row-{id}"))?;
    restarted.press(&format!("id:trash-restore-{id}"))?;
    wait_until(
        &mut restarted,
        |app| has_text(app, "Restored “note.md” to its original location."),
        "restored notice after restart",
    )?;
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    wait_until(
        &mut restarted,
        |app| !present(app, &format!("id:trash-row-{id}")).unwrap_or(true),
        "restored row disappears after refresh",
    )?;
    open_disk_file(&mut restarted, &path)?;
    assert_eq!(editor_text(&restarted), "hello");
    Ok(())
}

#[test]
fn occupied_target_refuses_with_exact_copy_keeps_entry_and_retry_succeeds() -> Result<(), String> {
    let (mut app, base) = start_root_app("restore-occupied", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    let id = only_entry_id(&base);
    std::fs::write(&path, b"new-occupant").map_err(|error| error.to_string())?;
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .map_err(|error| error.to_string())?;
    open_trash_panel(&mut app)?;
    app.wait_for(&format!("id:trash-row-{id}"))?;
    app.press(&format!("id:trash-restore-{id}"))?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Can’t restore “note.md” because its original location is occupied. Nothing was overwritten.",
    )?;
    assert!(present(&app, &format!("id:trash-row-{id}"))?);
    assert!(app.screen().enabled(&format!("id:trash-restore-{id}"))?);
    assert_eq!(std::fs::read(&path).unwrap(), b"new-occupant");
    assert!(
        root_path(&base)
            .join("trash/v1/entries")
            .join(&id)
            .join("payload")
            .exists()
    );

    std::fs::remove_file(&path).map_err(|error| error.to_string())?;
    app.press(&format!("id:trash-restore-{id}"))?;
    wait_until(
        &mut app,
        |app| has_text(app, "Restored “note.md” to its original location."),
        "retry restore notice",
    )?;
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    Ok(())
}

#[test]
fn restore_needs_attention_failure_keeps_row_and_shows_exact_copy() -> Result<(), String> {
    let provider = Arc::new(FakePanelProvider::new(
        vec![ListStep::Immediate(TrashListOutcome::Listed(vec![
            entry_info(
                "aa11",
                "note.md",
                TrashState::Retired,
                true,
                true,
                None,
                None,
            ),
        ]))],
        vec![RestoreStep::Immediate(TrashRestoreOutcome::NeedsAttention(
            TrashRefusal::NeedsAttention,
        ))],
        Vec::new(),
    ));
    let (mut app, _base) = start_root_app("restore-attention", Some(provider))?;
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.press("id:trash-restore-aa11")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Needs attention: the restore needs recovery before it can finish.",
    )?;
    assert!(present(&app, "id:trash-row-aa11")?);
    Ok(())
}
