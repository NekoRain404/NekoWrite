use std::sync::Arc;

use nekooffice_platform::trash::{TrashDeleteOutcome, TrashListOutcome, TrashRefusal, TrashState};

use super::support::*;
use super::{begin_confirm_move, open_note, start_root_app};

#[test]
fn real_delete_cancel_keeps_entry_confirm_removes_and_restart_stays_empty() -> Result<(), String> {
    let (mut app, base) = start_root_app("delete-real", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(!path.exists());
    let id = only_entry_id(&base);
    open_trash_panel(&mut app)?;
    app.wait_for(&format!("id:trash-row-{id}"))?;
    app.press(&format!("id:trash-delete-{id}"))?;
    app.wait_for("id:trash-delete-dialog")?;
    assert_eq!(
        view_text(&app, "id:trash-delete-title"),
        "Delete “note.md” permanently?"
    );
    app.press("id:trash-delete-cancel")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    assert!(present(&app, &format!("id:trash-row-{id}"))?);
    assert!(
        root_path(&base)
            .join("trash/v1/entries")
            .join(&id)
            .join("payload")
            .exists()
    );

    app.press(&format!("id:trash-delete-{id}"))?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    wait_until(
        &mut app,
        |app| has_text(app, "Deleted “note.md” permanently."),
        "delete success notice",
    )?;
    wait_until(
        &mut app,
        |app| !present(app, &format!("id:trash-row-{id}")).unwrap_or(true),
        "deleted row disappears",
    )?;
    assert!(!root_path(&base).join("trash/v1/entries").join(&id).exists());
    assert!(!path.exists(), "permanent delete never restores the source");
    drop(app);

    let mut restarted = start_app(&base, None, fake_history())?;
    authorize_existing_root(&mut restarted)?;
    open_trash_panel(&mut restarted)?;
    wait_text(&mut restarted, "id:trash-empty", "Recycle Bin is empty")?;
    Ok(())
}

#[test]
fn delete_failure_and_unknown_keep_entry_and_show_exact_name_copy() -> Result<(), String> {
    let provider = Arc::new(FakePanelProvider::new(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry_info(
                "cc33",
                "note.md",
                TrashState::Retired,
                true,
                true,
                None,
                None,
            )])),
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry_info(
                "cc33",
                "note.md",
                TrashState::Retired,
                true,
                true,
                None,
                None,
            )])),
        ],
        Vec::new(),
        vec![
            DeleteStep::Immediate(TrashDeleteOutcome::Refused(TrashRefusal::Unavailable)),
            DeleteStep::Immediate(TrashDeleteOutcome::Unknown),
        ],
    ));
    let (mut app, _base) = start_root_app("delete-failures", Some(provider))?;
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-cc33")?;
    app.press("id:trash-delete-cc33")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Couldn’t delete “note.md”. It is still in Recycle Bin.",
    )?;
    assert!(present(&app, "id:trash-row-cc33")?);
    app.press("id:trash-delete-cc33")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Couldn’t delete “note.md”. It is still in Recycle Bin.",
    )?;
    assert!(present(&app, "id:trash-row-cc33")?);
    Ok(())
}
