use std::sync::Arc;

use super::support::*;
use super::{begin_confirm_move, open_note, start_root_app};

#[test]
fn clean_move_confirm_copy_cancel_and_real_restore_round_trip() -> Result<(), String> {
    let (mut app, base) = start_root_app("move-clean", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    assert_eq!(
        view_text(&app, "id:note-trash-open"),
        "Move to Recycle Bin…"
    );
    assert!(app.screen().enabled("id:note-trash-open")?);

    begin_confirm_move(&mut app)?;
    assert_eq!(
        view_text(&app, "id:trash-confirm-title"),
        "Move “note.md” to Recycle Bin?"
    );
    assert_eq!(
        view_text(&app, "id:trash-confirm-description"),
        "It will leave this data folder and stay recoverable until you delete it permanently."
    );
    assert_eq!(
        view_text(&app, "id:trash-confirm-move"),
        "Move to Recycle Bin"
    );
    assert_eq!(view_text(&app, "id:trash-confirm-cancel"), "Cancel");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:trash-confirm-dialog"))?
            .expect("dialog")
            .name,
        "Move “note.md” to Recycle Bin?"
    );
    // IME composition pending disables both modal actions and keeps it open.
    app.compose("id:note-editor", "ni")?;
    assert!(!app.screen().enabled("id:trash-confirm-move")?);
    assert!(!app.screen().enabled("id:trash-confirm-cancel")?);
    app.press_key("escape")?;
    assert!(present(&app, "id:trash-confirm-dialog")?);
    app.press_at(
        "id:trash-confirm-backdrop",
        nsh_core::geometry::point(nsh_core::geometry::px(20.0), nsh_core::geometry::px(20.0)),
    )?;
    assert!(present(&app, "id:trash-confirm-dialog")?);
    app.compose("id:note-editor", "")?;
    assert!(app.screen().enabled("id:trash-confirm-move")?);
    app.press("id:trash-confirm-cancel")?;
    wait_gone(&mut app, "id:trash-confirm-dialog")?;
    assert!(path.exists());
    assert!(present(&app, "id:note-tab-1")?);

    // Escape and backdrop cancel; Escape does not move anything.
    begin_confirm_move(&mut app)?;
    app.press_key("escape")?;
    wait_gone(&mut app, "id:trash-confirm-dialog")?;
    assert!(path.exists());
    begin_confirm_move(&mut app)?;
    app.press_at(
        "id:trash-confirm-backdrop",
        nsh_core::geometry::point(nsh_core::geometry::px(20.0), nsh_core::geometry::px(20.0)),
    )?;
    wait_gone(&mut app, "id:trash-confirm-dialog")?;
    assert!(path.exists());

    // Focus order is confirm -> cancel -> confirm; Enter after two Tabs moves.
    begin_confirm_move(&mut app)?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(!path.exists(), "source must leave the original path");
    open_trash_panel(&mut app)?;
    let id = only_entry_id(&base);
    app.wait_for(&format!("id:trash-row-{id}"))?;
    app.press(&format!("id:trash-restore-{id}"))?;
    wait_until(
        &mut app,
        |app| has_text(app, "Restored “note.md” to its original location."),
        "restore notice",
    )?;
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    Ok(())
}

#[test]
fn dirty_dialog_copy_cancel_focus_backdrop_and_ime_matrix() -> Result<(), String> {
    let (mut app, base) = start_root_app("move-dirty-dialog", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "change")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 note.md •");

    // IME composition disables the entry; finishing composition re-enables it.
    app.compose("id:note-editor", "ni")?;
    assert!(!app.screen().enabled("id:note-trash-open")?);
    app.compose("id:note-editor", "")?;
    assert!(app.screen().enabled("id:note-trash-open")?);

    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    assert_eq!(
        view_text(&app, "id:trash-dirty-title"),
        "Save changes before moving “note.md” to Recycle Bin?"
    );
    assert_eq!(view_text(&app, "id:trash-save-move"), "Save and Move");
    assert_eq!(view_text(&app, "id:trash-discard-move"), "Discard and Move");
    assert_eq!(view_text(&app, "id:trash-dirty-cancel"), "Cancel");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:trash-dirty-dialog"))?
            .expect("dialog")
            .name,
        "Save changes before moving “note.md” to Recycle Bin?"
    );

    // First focused control is Save and Move; Tab reaches Discard then Cancel.
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    assert!(path.exists());
    assert_eq!(editor_text(&app), "change");

    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press_key("escape")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    assert!(path.exists());

    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press_at(
        "id:trash-dirty-backdrop",
        nsh_core::geometry::point(nsh_core::geometry::px(20.0), nsh_core::geometry::px(20.0)),
    )?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    assert!(path.exists());
    assert_eq!(editor_text(&app), "change");

    // IME composition pending keeps the modal open and disables actions.
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.compose("id:note-editor", "ni")?;
    assert!(!app.screen().enabled("id:trash-save-move")?);
    assert!(!app.screen().enabled("id:trash-discard-move")?);
    assert!(!app.screen().enabled("id:trash-dirty-cancel")?);
    app.press_key("escape")?;
    assert!(present(&app, "id:trash-dirty-dialog")?);
    app.press_at(
        "id:trash-dirty-backdrop",
        nsh_core::geometry::point(nsh_core::geometry::px(20.0), nsh_core::geometry::px(20.0)),
    )?;
    assert!(present(&app, "id:trash-dirty-dialog")?);
    app.compose("id:note-editor", "")?;
    assert!(app.screen().enabled("id:trash-save-move")?);
    app.press("id:trash-dirty-cancel")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    assert!(path.exists());
    assert_eq!(editor_text(&app), "change");
    Ok(())
}

#[test]
fn save_and_move_failure_keeps_tab_and_success_closes_after_save() -> Result<(), String> {
    let (mut app, base) = start_root_app("move-save-failure", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "changed")?;
    // Change the file on disk so the bound save preflight refuses.
    std::fs::write(&path, b"external-change").map_err(|error| error.to_string())?;
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .map_err(|error| error.to_string())?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press("id:trash-save-move")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    wait_text(
        &mut app,
        "id:bootstrap-status",
        "Couldn’t save. The document was not moved.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert!(path.exists());
    assert_eq!(editor_text(&app), "changed");
    assert!(!present(&app, "id:note-close-prompt")?);
    // Reservation was released after the determined save failure.
    assert!(app.screen().enabled("id:note-trash-open")?);

    let (mut app, base) = start_root_app("move-save-success", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "changed")?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press("id:trash-save-move")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(
        !path.exists(),
        "save and move removed the source after saving"
    );
    open_trash_panel(&mut app)?;
    wait_until(
        &mut app,
        |app| has_text(app, "note.md"),
        "moved row in recycle bin",
    )?;
    Ok(())
}

#[test]
fn discard_and_move_failure_keeps_memory_content_and_success_closes_after_move()
-> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownDropCapture));
    let (mut app, base) = start_root_app("move-discard-failure", Some(provider))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "draft")?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press("id:trash-discard-move")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Couldn’t move the document to Recycle Bin. Nothing was changed.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 note.md •");
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(app.screen().enabled("id:note-trash-open")?);

    let (mut app, base) = start_root_app("move-discard-success", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "draft")?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    app.press("id:trash-discard-move")?;
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(!path.exists());
    open_trash_panel(&mut app)?;
    wait_until(
        &mut app,
        |app| has_text(app, "note.md"),
        "discarded file moved to recycle bin",
    )?;
    Ok(())
}

#[test]
fn reservation_freezes_edits_save_copy_open_close_navigation_palette_and_search()
-> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::Real));
    let gate = Gate::new();
    provider.block_retire(gate.clone());
    let (mut app, base) = start_root_app("move-reservation", Some(provider.clone()))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    wait_text(&mut app, "id:trash-moving", "Moving to Recycle Bin…")?;
    assert!(provider.retire_calls() == 1);

    assert!(!app.screen().enabled("id:note-trash-open")?);
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(
        view_text(&app, "id:note-save-reason"),
        "A recycle-bin operation is still finishing; try again."
    );
    assert!(!app.screen().enabled("id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "hello", "editor mutation is ignored");
    let status_before_undo = view_text(&app, "id:bootstrap-status");
    assert_ne!(
        status_before_undo, "A recycle-bin operation is still finishing; try again.",
        "test must start from a non-busy status to detect stale feedback"
    );
    app.press_key("mod+z")?;
    assert_eq!(
        view_text(&app, "id:bootstrap-status"),
        status_before_undo,
        "Note Ctrl+Z must not emit TeX/trash feedback while pass-through is active"
    );
    app.press_key("mod+shift+z")?;
    assert_eq!(
        view_text(&app, "id:bootstrap-status"),
        status_before_undo,
        "Note Ctrl+Shift+Z must not emit TeX/trash feedback while pass-through is active"
    );
    app.press_key("mod+s")?;
    assert_eq!(
        view_text(&app, "id:bootstrap-status"),
        "A recycle-bin operation is still finishing; try again."
    );
    app.press_key("mod+shift+p")?;
    assert!(!present(&app, "id:command-palette")?);
    app.press_key("mod+k")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    app.press_key("mod+n")?;
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:command-home")?;
    assert!(present(&app, "id:note-editor")?);
    assert!(!present(&app, "id:page-home")?);
    app.press("id:note-tab-close-1")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);
    app.press_window_close("main")?;
    assert!(present(&app, "id:note-editor")?);
    assert!(!present(&app, "id:note-close-prompt")?);

    gate.release();
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(!path.exists());
    open_trash_panel(&mut app)?;
    wait_until(
        &mut app,
        |app| has_text(app, "note.md"),
        "moved entry after waiting",
    )?;
    Ok(())
}

#[test]
fn unknown_move_waits_in_checking_until_reconcile_is_determined() -> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownAfterReal));
    let gate = Gate::new();
    provider.block_first_recover(gate.clone());
    provider.undecided_lists(2);
    let (mut app, base) = start_root_app("move-unknown-retry", Some(provider.clone()))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    wait_text(
        &mut app,
        "id:trash-checking",
        "Checking whether “note.md” was moved…",
    )?;
    // Reservation stays active while recovery cannot decide.
    assert!(!app.screen().enabled("id:note-trash-open")?);
    assert!(!app.screen().enabled("id:note-save")?);
    assert!(!path.exists());
    app.press_key("mod+n")?;
    assert!(!present(&app, "id:note-tab-2")?);
    gate.release();
    wait_gone(&mut app, "id:note-tab-1")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().enabled("id:note-home-new-md")?);
    open_trash_panel(&mut app)?;
    wait_until(
        &mut app,
        |app| has_text(app, "note.md"),
        "retired entry after retried reconcile",
    )?;
    Ok(())
}

#[test]
fn unknown_move_that_recovery_determines_not_moved_releases_reservation_and_keeps_source()
-> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownDropCapture));
    let (mut app, base) = start_root_app("move-unknown-not-moved", Some(provider))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Couldn’t move the document to Recycle Bin. Nothing was changed.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(app.screen().enabled("id:note-trash-open")?);
    Ok(())
}

#[test]
fn capture_failure_position_and_disabled_matrix_are_exact() -> Result<(), String> {
    let provider = Arc::new(FakePanelProvider::new(Vec::new(), Vec::new(), Vec::new()));
    let (mut app, base) = start_root_app("move-failure", Some(provider))?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Couldn’t move the document to Recycle Bin. Nothing was changed.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(app.screen().enabled("id:note-trash-open")?);

    // Unbound memory tab is disabled but is not a file outside a root.
    let mut memory = start_app(&fresh_base("move-unbound"), None, fake_history())?;
    memory.wait_for("id:page-home")?;
    memory.press("id:note-home-new-md")?;
    memory.wait_for("id:note-editor")?;
    assert!(!memory.screen().enabled("id:note-trash-open")?);
    assert!(!present(&memory, "id:note-trash-reason")?);

    // File outside the authorized data folder is disabled with the exact reason.
    let (mut outside, base) = start_root_app("move-outside", None)?;
    let outside_path = base.join("outside.md");
    std::fs::write(&outside_path, b"outside").map_err(|error| error.to_string())?;
    std::fs::set_permissions(
        &outside_path,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .map_err(|error| error.to_string())?;
    open_disk_file(&mut outside, &outside_path)?;
    assert!(!outside.screen().enabled("id:note-trash-open")?);
    wait_text(
        &mut outside,
        "id:note-trash-reason",
        "Move to Recycle Bin is unavailable for files outside the authorized data folder.",
    )?;

    // A bound file with no authorized root shows the same exact reason.
    let mut no_root = start_app(&fresh_base("move-no-root"), None, fake_history())?;
    let no_root_path = write_root_file(&fresh_base("move-no-root-file"), "note.md", b"no root");
    open_disk_file(&mut no_root, &no_root_path)?;
    assert!(!no_root.screen().enabled("id:note-trash-open")?);
    wait_text(
        &mut no_root,
        "id:note-trash-reason",
        "Move to Recycle Bin is unavailable for files outside the authorized data folder.",
    )?;
    Ok(())
}

#[test]
fn unknown_move_listing_needs_attention_fails_immediately_with_reason_and_releases()
-> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownAfterReal));
    provider.attention_lists(5, "The quarantine copy failed identity verification.");
    let (mut app, base) = start_root_app("move-needs-attention", Some(provider.clone()))?;
    let _path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Needs attention: The quarantine copy failed identity verification.",
    )?;
    assert_eq!(
        provider.list_calls(),
        1,
        "NeedsAttention must be determinate, not retried"
    );
    assert!(present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-trash-open")?);
    Ok(())
}

#[test]
fn unknown_move_with_permanent_recover_refusal_is_bounded_and_releases() -> Result<(), String> {
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::UnknownAfterReal));
    provider.refuse_recover();
    let (mut app, base) = start_root_app("move-permanent-refused", Some(provider.clone()))?;
    let _path = open_note(&mut app, &base, "note.md", b"hello")?;
    begin_confirm_move(&mut app)?;
    let started = std::time::Instant::now();
    app.press("id:trash-confirm-move")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Needs attention: the move needs recovery before it can finish.",
    )?;
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(
        provider.recover_calls() > 1 && provider.recover_calls() < 64,
        "reconcile retries must be bounded: {}",
        provider.recover_calls()
    );
    assert_eq!(provider.list_calls(), 0);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-trash-open")?);
    Ok(())
}

#[test]
fn capture_unknown_never_matches_a_same_name_older_retired_entry() -> Result<(), String> {
    let base = fresh_base("move-same-name-old");
    prepare_existing_root(&base);
    let old_id = prepare_retired_entry(&base, "old/note.md", b"old");
    let provider = Arc::new(ScriptedRealProvider::new(RetireMode::Real));
    provider.unknown_capture_after_real();
    let mut app = start_app(&base, Some(provider), fake_history())?;
    authorize_existing_root(&mut app)?;
    let current = write_root_file(&base, "current/note.md", b"new");
    open_disk_file(&mut app, &current)?;
    begin_confirm_move(&mut app)?;
    app.press("id:trash-confirm-move")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "Couldn’t move the document to Recycle Bin. Nothing was changed.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(std::fs::read(&current).unwrap(), b"new");
    assert!(app.screen().enabled("id:note-trash-open")?);
    let entries = root_path(&base).join("trash/v1/entries");
    let ids: Vec<String> = std::fs::read_dir(&entries)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        ids,
        vec![old_id],
        "new uncommitted capture must be cleaned, old entry kept"
    );
    Ok(())
}

#[test]
fn save_and_move_stale_revision_rechecks_before_reservation() -> Result<(), String> {
    let (mut app, base) = start_root_app("move-save-stale", None)?;
    let path = open_note(&mut app, &base, "note.md", b"hello")?;
    replace_editor(&mut app, "change")?;
    app.press("id:note-trash-open")?;
    app.wait_for("id:trash-dirty-dialog")?;
    // Simulate a document revision change while the confirmation is open.
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("!"))?;
    wait_until(
        &mut app,
        |app| view_text(app, "id:note-revision") != "Revision 2",
        "editor revision advanced behind the dialog",
    )?;
    app.press("id:trash-save-move")?;
    wait_gone(&mut app, "id:trash-dirty-dialog")?;
    wait_text(
        &mut app,
        "id:note-trash-error",
        "This document changed before it could be moved. Nothing was moved.",
    )?;
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(app.screen().enabled("id:note-trash-open")?);
    assert!(!root_path(&base).join("trash/v1/entries").exists());
    Ok(())
}
