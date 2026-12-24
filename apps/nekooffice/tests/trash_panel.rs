//! Home recycle-bin panel, delete modal, copy and focus/backdrop/IME matrix.

#![cfg(target_os = "linux")]

use std::sync::Arc;

use nekooffice_app::startup_migration::root_session::TrashProvider;
use nekooffice_platform::trash::{
    TrashDeleteOutcome, TrashEntryInfo, TrashListOutcome, TrashRefusal, TrashRestoreOutcome,
    TrashState,
};
use nsh_core::geometry::{point, px};
use nsh_testing::Headless;

#[path = "trash_support/mod.rs"]
mod support;
use support::*;

fn entry(id: &str, name: &str) -> TrashEntryInfo {
    entry_info(id, name, TrashState::Retired, true, true, None, None)
}

fn attention(id: &str, name: &str) -> TrashEntryInfo {
    entry_info(
        id,
        name,
        TrashState::NeedsAttention,
        false,
        false,
        Some("The restore temporary file is missing."),
        Some("quarantine-1"),
    )
}

fn provider(
    lists: Vec<ListStep>,
    restores: Vec<RestoreStep>,
    deletes: Vec<DeleteStep>,
) -> Arc<FakePanelProvider> {
    Arc::new(FakePanelProvider::new(lists, restores, deletes))
}

fn authorized(tag: &str, provider: Arc<FakePanelProvider>) -> (Headless, std::path::PathBuf) {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let mut app = start_app(
        &base,
        Some(provider as Arc<dyn TrashProvider>),
        fake_history(),
    )
    .expect("app starts");
    authorize_existing_root(&mut app).expect("root authorized");
    (app, base)
}

#[test]
fn home_trash_panel_is_reachable_empty_and_closes_without_root() -> Result<(), String> {
    let base = fresh_base("panel-no-root");
    let mut app = start_app(&base, None, fake_history())?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:trash-open")?);
    assert_eq!(view_text(&app, "id:trash-open"), "Recycle Bin…");
    let layout = app.screen().layout("id:trash-open")?.expect("layout");
    assert!(!layout.hidden && !layout.clipped);
    app.press("id:trash-open")?;
    app.wait_for("id:trash-panel")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Open the vault that contains this document to restore it.",
    )?;
    assert_eq!(view_text(&app, "id:trash-close"), "Close");
    app.press("id:trash-close")?;
    wait_gone(&mut app, "id:trash-panel")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn empty_panel_uses_frozen_empty_copy_and_keeps_home_focus_reachable() -> Result<(), String> {
    let provider = provider(
        vec![ListStep::Immediate(TrashListOutcome::Listed(Vec::new()))],
        Vec::new(),
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-empty", provider.clone());
    open_trash_panel(&mut app)?;
    wait_text(&mut app, "id:trash-empty", "Recycle Bin is empty")?;
    assert!(
        has_text(
            &app,
            "Deleted documents stay here until they are deleted permanently."
        ) || has_text(
            &app,
            "Deleted documents stay here until you delete them permanently."
        )
    );
    assert!(!present(&app, "id:trash-loading")?);
    assert_eq!(provider.list_calls(), 1);
    // The panel is not a modal: Home navigation stays reachable and the close
    // control returns to the same Home surface.
    app.press("id:trash-close")?;
    wait_gone(&mut app, "id:trash-panel")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn needs_attention_rows_are_read_only_and_copy_is_exact() -> Result<(), String> {
    let provider = provider(
        vec![ListStep::Immediate(TrashListOutcome::Listed(vec![
            entry("aa11", "note.md"),
            attention("bb22", "bad.md"),
        ]))],
        Vec::new(),
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-attention", provider.clone());
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.wait_for("id:trash-row-bb22")?;
    assert!(app.screen().enabled("id:trash-restore-aa11")?);
    assert!(app.screen().enabled("id:trash-delete-aa11")?);
    assert!(!app.screen().enabled("id:trash-restore-bb22")?);
    assert!(!app.screen().enabled("id:trash-delete-bb22")?);
    wait_text(
        &mut app,
        "id:trash-attention-bb22",
        "Needs attention: The restore temporary file is missing.",
    )?;
    assert!(has_text(&app, "Quarantine: quarantine-1"));
    assert!(present(&app, "id:trash-needs-attention")?);
    assert!(present(&app, "id:trash-row-aa11")?);
    let _ = app.press("id:trash-restore-bb22");
    let _ = app.press("id:trash-delete-bb22");
    assert_eq!(provider.restore_calls(), 0);
    assert_eq!(provider.delete_calls(), 0);
    Ok(())
}

#[test]
fn restore_success_refresh_and_failure_occupied_copy_are_exact() -> Result<(), String> {
    let provider = provider(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(Vec::new())),
        ],
        vec![
            RestoreStep::Immediate(TrashRestoreOutcome::Restored {
                entry_id: "aa11".to_owned(),
            }),
            RestoreStep::Immediate(TrashRestoreOutcome::Refused(TrashRefusal::Exists)),
        ],
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-restore", provider.clone());
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.press("id:trash-restore-aa11")?;
    wait_until(
        &mut app,
        |app| view_text(app, "id:trash-notice") == "Restored “note.md” to its original location.",
        "restore success notice",
    )?;
    assert_eq!(provider.restore_calls(), 1);
    assert!(provider.list_calls() >= 2);

    let provider = self::provider(
        vec![ListStep::Immediate(TrashListOutcome::Listed(vec![entry(
            "bb22",
            "occupied.md",
        )]))],
        vec![RestoreStep::Immediate(TrashRestoreOutcome::Refused(
            TrashRefusal::Exists,
        ))],
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-restore-occupied", provider);
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-bb22")?;
    app.press("id:trash-restore-bb22")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Can’t restore “occupied.md” because its original location is occupied. Nothing was overwritten.",
    )?;
    assert!(present(&app, "id:trash-row-bb22")?);
    Ok(())
}

#[test]
fn delete_modal_focus_order_escape_backdrop_cancel_confirm_and_copy() -> Result<(), String> {
    let provider = provider(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(Vec::new())),
        ],
        Vec::new(),
        vec![DeleteStep::Immediate(TrashDeleteOutcome::Deleted {
            entry_id: "aa11".to_owned(),
        })],
    );
    let (mut app, _base) = authorized("panel-delete", provider.clone());
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;

    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    assert_eq!(
        view_text(&app, "id:trash-delete-title"),
        "Delete “note.md” permanently?"
    );
    assert_eq!(
        view_text(&app, "id:trash-delete-description"),
        "This cannot be undone."
    );
    assert_eq!(
        view_text(&app, "id:trash-delete-confirm"),
        "Delete Permanently"
    );
    assert_eq!(view_text(&app, "id:trash-delete-cancel"), "Cancel");

    // The modal auto-focuses its first control (confirm); Tab cycles to cancel
    // and Enter cancels without deleting, leaving focus contained in the modal.
    app.press_key("tab")?;
    app.press_key("enter")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    assert_eq!(provider.delete_calls(), 0);
    assert!(present(&app, "id:trash-row-aa11")?);

    // Escape cancels.
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press_key("escape")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    assert_eq!(provider.delete_calls(), 0);

    // Backdrop press cancels.
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press_at("id:trash-delete-backdrop", point(px(20.0), px(20.0)))?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    assert_eq!(provider.delete_calls(), 0);

    // Confirm works, closes the modal, shows exact success copy and refreshes.
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    wait_text(
        &mut app,
        "id:trash-notice",
        "Deleted “note.md” permanently.",
    )?;
    assert_eq!(provider.delete_calls(), 1);
    assert!(provider.list_calls() >= 2);
    Ok(())
}

#[test]
fn delete_failure_copy_and_pending_escape_do_not_cancel_in_flight() -> Result<(), String> {
    let gate = Gate::new();
    let provider = self::provider(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
        ],
        Vec::new(),
        vec![
            DeleteStep::Blocked {
                gate: gate.clone(),
                outcome: TrashDeleteOutcome::Deleted {
                    entry_id: "aa11".to_owned(),
                },
            },
            DeleteStep::Immediate(TrashDeleteOutcome::Refused(TrashRefusal::Unavailable)),
        ],
    );
    let (mut app, _base) = authorized("panel-delete-pending", provider.clone());
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(4)));
    wait_until(
        &mut app,
        |app| {
            !app.screen()
                .enabled("id:trash-delete-cancel")
                .unwrap_or(true)
        },
        "delete working disables cancel",
    )?;
    app.press_key("escape")?;
    app.press_at("id:trash-delete-backdrop", point(px(20.0), px(20.0)))?;
    assert!(present(&app, "id:trash-delete-dialog")?);
    gate.release();
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    wait_text(
        &mut app,
        "id:trash-notice",
        "Deleted “note.md” permanently.",
    )?;

    // Failure path keeps the entry and shows exact failure copy with the name.
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    wait_text(
        &mut app,
        "id:trash-error",
        "Couldn’t delete “note.md”. It is still in Recycle Bin.",
    )?;
    assert!(present(&app, "id:trash-row-aa11")?);
    Ok(())
}

#[test]
fn loading_state_and_old_list_result_cannot_clobber_a_newer_panel() -> Result<(), String> {
    let gate = Gate::new();
    let provider = self::provider(
        vec![
            ListStep::Blocked {
                gate: gate.clone(),
                outcome: TrashListOutcome::Listed(vec![entry("old1", "old.md")]),
            },
            ListStep::Immediate(TrashListOutcome::Listed(Vec::new())),
        ],
        Vec::new(),
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-stale-list", provider);
    app.wait_for("id:page-home")?;
    app.press("id:trash-open")?;
    app.wait_for("id:trash-panel")?;
    app.wait_for("id:trash-loading")?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(4)));
    app.press("id:trash-close")?;
    wait_gone(&mut app, "id:trash-panel")?;
    open_trash_panel(&mut app)?;
    // A second list cannot overtake the blocked first worker; reopening shows
    // Busy instead of queueing a competing write. The older result is rejected
    // by generation when it finally arrives.
    wait_text(
        &mut app,
        "id:trash-error",
        "A recycle-bin operation is still finishing; try again.",
    )?;
    gate.release();
    app.next_change(std::time::Duration::from_millis(120))?;
    assert!(!present(&app, "id:trash-row-old1")?);
    assert_eq!(
        view_text(&app, "id:trash-error"),
        "A recycle-bin operation is still finishing; try again."
    );
    Ok(())
}

fn wait_gate(app: &mut Headless, gate: &Arc<Gate>) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !gate.wait_entered(std::time::Duration::from_millis(20)) {
        if std::time::Instant::now() >= deadline {
            return Err("timed out waiting for worker gate".to_owned());
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
    Ok(())
}

fn assert_panel_busy_gates(app: &mut Headless) -> Result<(), String> {
    assert!(present(app, "id:bootstrap-root")?);
    assert!(!app.screen().enabled("id:note-home-new-md")?);
    assert!(!app.screen().enabled("id:settings-open")?);
    assert!(!app.screen().enabled("id:check-data-locations")?);
    assert!(!app.screen().enabled("id:command-templates")?);
    let _ = app.press("id:settings-open");
    assert!(!present(app, "id:settings-panel")?);
    let _ = app.press("id:check-data-locations");
    assert!(!present(app, "id:data-location-panel")?);
    let _ = app.press("id:command-templates");
    assert!(present(app, "id:page-home")?);
    assert!(!present(app, "id:page-templates")?);
    app.press_window_close("main")?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(app, "id:bootstrap-root")?);
    assert!(!present(app, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn list_worker_in_flight_blocks_window_close_navigation_settings_and_home() -> Result<(), String> {
    let gate = Gate::new();
    let provider = self::provider(
        vec![ListStep::Blocked {
            gate: gate.clone(),
            outcome: TrashListOutcome::Listed(Vec::new()),
        }],
        Vec::new(),
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-gate-list", provider);
    app.wait_for("id:page-home")?;
    app.press("id:trash-open")?;
    app.wait_for("id:trash-panel")?;
    app.wait_for("id:trash-loading")?;
    wait_gate(&mut app, &gate)?;
    assert_panel_busy_gates(&mut app)?;
    gate.release();
    wait_text(&mut app, "id:trash-empty", "Recycle Bin is empty")?;
    assert!(app.screen().enabled("id:settings-open")?);
    Ok(())
}

#[test]
fn restore_worker_in_flight_blocks_window_close_navigation_settings_and_home() -> Result<(), String>
{
    let gate = Gate::new();
    let provider = self::provider(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(Vec::new())),
        ],
        vec![RestoreStep::Blocked {
            gate: gate.clone(),
            outcome: TrashRestoreOutcome::Restored {
                entry_id: "aa11".to_owned(),
            },
        }],
        Vec::new(),
    );
    let (mut app, _base) = authorized("panel-gate-restore", provider);
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.press("id:trash-restore-aa11")?;
    wait_gate(&mut app, &gate)?;
    assert!(!app.screen().enabled("id:trash-restore-aa11")?);
    assert_panel_busy_gates(&mut app)?;
    gate.release();
    wait_until(
        &mut app,
        |app| has_text(app, "Restored “note.md” to its original location."),
        "restore completes after gate",
    )?;
    Ok(())
}

#[test]
fn delete_worker_in_flight_blocks_window_close_and_escape_cancel() -> Result<(), String> {
    let gate = Gate::new();
    let provider = self::provider(
        vec![
            ListStep::Immediate(TrashListOutcome::Listed(vec![entry("aa11", "note.md")])),
            ListStep::Immediate(TrashListOutcome::Listed(Vec::new())),
        ],
        Vec::new(),
        vec![DeleteStep::Blocked {
            gate: gate.clone(),
            outcome: TrashDeleteOutcome::Deleted {
                entry_id: "aa11".to_owned(),
            },
        }],
    );
    let (mut app, _base) = authorized("panel-gate-delete", provider);
    open_trash_panel(&mut app)?;
    app.wait_for("id:trash-row-aa11")?;
    app.press("id:trash-delete-aa11")?;
    app.wait_for("id:trash-delete-dialog")?;
    app.press("id:trash-delete-confirm")?;
    wait_gate(&mut app, &gate)?;
    app.press_window_close("main")?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(&app, "id:trash-delete-dialog")?);
    app.press_key("escape")?;
    assert!(present(&app, "id:trash-delete-dialog")?);
    gate.release();
    wait_gone(&mut app, "id:trash-delete-dialog")?;
    wait_until(
        &mut app,
        |app| has_text(app, "Deleted “note.md” permanently."),
        "delete completes after gate",
    )?;
    Ok(())
}
