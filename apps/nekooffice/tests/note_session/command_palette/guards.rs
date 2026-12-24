use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

const IME_PENDING: &str = "Finish (Enter) or cancel (Esc) the input method composition first.";
const COMPOSING: &str = "Composition pending (preedit is not document text)";
const CLOSE_RECONCILING: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";

fn assert_no_palette(app: &Headless) -> Result<(), String> {
    assert!(!present(app, PALETTE)?);
    assert!(!present(app, INPUT)?);
    Ok(())
}

fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn focus_trap_cycles_input_and_close_and_skips_rows() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "x");

    open_palette(&mut app)?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("y")?;
    assert_eq!(palette_input(&app), "y");
    app.press_key("shift+tab")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("z")?;
    assert_eq!(editor_text(&app), "xz");
    Ok(())
}

#[test]
fn composition_disables_close_and_blocks_actions_then_recovers() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.compose(INPUT, "n")?;
    assert!(!app.screen().enabled("id:command-palette-close")?);
    assert!(selected_is(&app, NEW_MD)?);
    app.press_key("down")?;
    app.press_key("up")?;
    assert!(selected_is(&app, NEW_MD)?);
    let _ = app.press("id:command-palette-item-note.save");
    let _ = app.press("id:command-palette-close");
    use nsh_core::geometry::{point, px};
    app.press_at("id:command-palette-backdrop", point(px(20.0), px(20.0)))?;
    assert!(present(&app, PALETTE)?);
    assert!(!present(&app, "id:note-save-pending")?);
    assert_eq!(fake_tabs(&app)?, 1);
    app.press_key("escape")?;
    assert!(present(&app, PALETTE)?);
    assert!(!app.screen().enabled("id:command-palette-close")?);
    app.press_key("tab")?;
    assert!(!app.screen().enabled("id:command-palette-close")?);
    // A plain character after Tab must still land in the composed input, not
    // a disabled Close control or the editor behind the modal.
    let before = app.screen().input_field_text(INPUT)?.map(str::to_owned);
    app.press_key("x")?;
    let after = app.screen().input_field_text(INPUT)?.map(str::to_owned);
    assert_ne!(before, after);
    assert_eq!(after.as_deref(), Some("x"));
    assert_eq!(editor_text(&app), "");
    assert!(!app.screen().enabled("id:command-palette-close")?);
    app.compose(INPUT, "")?;
    assert!(app.screen().enabled("id:command-palette-close")?);

    app.clear(INPUT)?;
    app.type_text(INPUT, "save")?;
    assert!(selected_is(&app, SAVE)?);
    app.compose(INPUT, "s")?;
    app.press_key("enter")?;
    assert!(present(&app, PALETTE)?);
    assert!(!present(&app, "id:note-save-pending")?);
    assert_eq!(fake_tabs(&app)?, 1);
    app.press_key("escape")?;
    if present(&app, PALETTE)? {
        app.compose(INPUT, "")?;
        app.press_key("escape")?;
    }
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("q")?;
    assert_eq!(editor_text(&app), "q");
    Ok(())
}

fn fake_tabs(app: &Headless) -> Result<usize, String> {
    let mut count = 0;
    for number in 1..=8 {
        if present(app, &format!("id:note-tab-{number}"))? {
            count += 1;
        }
    }
    Ok(count)
}

#[test]
fn repeated_mod_shift_p_selects_utf16_and_composing_only_focuses() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "alpha")?;
    app.press_key("mod+shift+p")?;
    app.press_key("x")?;
    assert_eq!(palette_input(&app), "x");

    app.clear(INPUT)?;
    app.paste(INPUT, &nsh_core::PasteEvent::new("a😀b"))?;
    app.press_key("mod+shift+p")?;
    app.press_key("z")?;
    assert_eq!(palette_input(&app), "z");

    app.clear(INPUT)?;
    app.type_text(INPUT, "alpha")?;
    app.compose(INPUT, "ni")?;
    app.press_key("mod+shift+p")?;
    app.compose(INPUT, "")?;
    app.press_key("y")?;
    assert_eq!(palette_input(&app), "alphay");
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn open_palette_blocks_existing_shortcuts_and_restores_them_after_close() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("body"))?;
    open_palette(&mut app)?;
    for key in [
        "mod+n",
        "mod+s",
        "mod+w",
        "mod+k",
        "mod+tab",
        "mod+shift+tab",
    ] {
        app.press_key(key)?;
    }
    assert!(present(&app, PALETTE)?);
    assert_eq!(palette_input(&app), "");
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(!present(&app, "id:note-search-overlay")?);
    assert!(equote_status_empty(&app)?);
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.press_key("mod+n")?;
    app.wait_for("id:note-tab-2")?;
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

fn equote_status_empty(app: &Headless) -> Result<bool, String> {
    Ok(!present(app, "id:note-save-running")? && !present(app, "id:note-save-status")?)
}

#[test]
fn search_open_reverse_guard_consumes_palette_shortcut() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    app.type_text("id:note-search-input", "needle")?;
    app.press_key("mod+shift+p")?;
    assert_no_palette(&app)?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(
        app.screen().input_field_text("id:note-search-input")?,
        Some("needle")
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    open_palette(&mut app)?;
    append_ok(&mut app)?;
    Ok(())
}

fn append_ok(app: &mut Headless) -> Result<(), String> {
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn home_panels_block_and_hidden_stale_panel_on_document_does_not() -> Result<(), String> {
    let mut settings = start_headless()?;
    settings.wait_for("id:page-home")?;
    settings.press("id:settings-open")?;
    settings.wait_for("id:settings-panel")?;
    settings.press_key("mod+shift+p")?;
    assert_no_palette(&settings)?;
    assert!(present(&settings, "id:settings-panel")?);
    settings.press("id:settings-close")?;
    settings.wait_for_gone("id:settings-panel", Duration::from_secs(2))?;
    open_palette(&mut settings)?;
    append_ok(&mut settings)?;

    let mut location = start_headless()?;
    location.wait_for("id:page-home")?;
    location.press("id:check-data-locations")?;
    location.wait_for("id:data-location-panel")?;
    location.press_key("mod+shift+p")?;
    assert_no_palette(&location)?;
    assert!(present(&location, "id:data-location-panel")?);

    let mut doc = start_headless()?;
    new_note(&mut doc, false)?;
    go_home(&mut doc)?;
    doc.press("id:check-data-locations")?;
    doc.wait_for("id:data-location-panel")?;
    doc.press("id:note-tab-1")?;
    doc.wait_for("id:note-editor")?;
    open_palette(&mut doc)?;
    append_ok(&mut doc)?;
    Ok(())
}

#[test]
fn zero_tabs_and_home_availability_matrix_is_exact() -> Result<(), String> {
    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    open_palette(&mut home)?;
    assert!(present(&home, NEW_MD)?);
    assert!(!present(&home, SAVE)?);
    assert!(!present(&home, CLOSE_TAB)?);
    assert!(!present(&home, SEARCH_TABS)?);
    append_ok(&mut home)?;

    let mut background = start_headless()?;
    new_note(&mut background, false)?;
    go_home(&mut background)?;
    open_palette(&mut background)?;
    assert!(present(&background, NEW_MD)?);
    assert!(!present(&background, SAVE)?);
    assert!(!present(&background, CLOSE_TAB)?);
    assert!(present(&background, SEARCH_TABS)?);
    append_ok(&mut background)?;
    Ok(())
}

#[test]
fn bound_clean_hides_save_dirty_shows_and_reconciling_shows_close_only() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_new::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    new_note(&mut app, false)?;
    crate::save_new::save_path(&mut app, crate::save_new::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 1);
    open_palette(&mut app)?;
    assert!(!present(&app, SAVE)?);
    assert!(present(&app, CLOSE_TAB)?);
    assert!(present(&app, SEARCH_TABS)?);
    append_ok(&mut app)?;
    app.type_text("id:note-editor", "!")?;
    open_palette(&mut app)?;
    assert!(present(&app, SAVE)?);
    append_ok(&mut app)?;

    let (mut reconcile, _selected, _existing) = crate::save_existing::start_existing_app(
        vec![crate::save_new::PortStep::Immediate(
            SelectedFileWriteOutcome::Unconfirmed,
        )],
        vec![crate::save_existing::ExistingStep::Immediate(
            nekooffice_platform::ExistingFileCheckOutcome::Changed,
        )],
    )?;
    new_note(&mut reconcile, false)?;
    crate::save_new::save_path(&mut reconcile, crate::save_new::VALID_PATH)?;
    reconcile.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut reconcile, crate::save_new::UNKNOWN)?;
    open_palette(&mut reconcile)?;
    assert!(!present(&reconcile, SAVE)?);
    assert!(present(&reconcile, CLOSE_TAB)?);
    assert!(present(&reconcile, NEW_MD)?);
    assert!(present(&reconcile, SEARCH_TABS)?);
    reconcile.type_text(INPUT, "close")?;
    reconcile.press_key("enter")?;
    reconcile.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    wait_text(&mut reconcile, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(present(&reconcile, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn editor_ime_pending_blocks_open_writes_status_and_preserves_preedit_and_save_feedback()
-> Result<(), String> {
    let (mut app, _fake) = crate::save_new::fake_app(vec![crate::save_new::PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("base"))?;
    crate::save_new::save_path(&mut app, crate::save_new::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    app.press_key("mod+shift+p")?;
    assert_no_palette(&app)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    app.compose("id:note-editor", "")?;
    open_palette(&mut app)?;
    append_ok(&mut app)?;
    Ok(())
}

#[test]
fn open_guard_states_block_without_clearing_prompt_pending_or_rename() -> Result<(), String> {
    let mut prompt = start_headless()?;
    new_note(&mut prompt, false)?;
    prompt.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    prompt.press("id:note-tab-close-1")?;
    prompt.wait_for("id:note-close-prompt")?;
    prompt.press_key("mod+shift+p")?;
    assert_no_palette(&prompt)?;
    assert!(present(&prompt, "id:note-close-prompt")?);
    assert_eq!(editor_text(&prompt), "draft");

    let mut memory = start_headless()?;
    memory.wait_for("id:page-home")?;
    memory.answer_picks_myself();
    memory.press("id:note-home-open-file")?;
    memory.wait_for("id:note-open-pending")?;
    memory.press_key("mod+shift+p")?;
    assert_no_palette(&memory)?;
    assert!(present(&memory, "id:note-open-pending")?);
    memory.answer_pick(Vec::new())?;

    let mut rename = start_headless()?;
    new_note(&mut rename, false)?;
    rename.paste("id:note-editor", &nsh_core::PasteEvent::new("old body"))?;
    crate::rename::begin_rename(&mut rename)?;
    rename.press_key("mod+shift+p")?;
    assert_no_palette(&rename)?;
    assert!(present(&rename, "id:note-rename-input")?);
    rename.compose("id:note-rename-input", "ni")?;
    rename.press_key("mod+shift+p")?;
    assert_no_palette(&rename)?;
    rename.press("id:note-rename-cancel")?;
    rename.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    open_palette(&mut rename)?;
    append_ok(&mut rename)?;
    Ok(())
}

#[test]
fn save_pending_and_save_copy_pending_block_without_cancelling() -> Result<(), String> {
    let gate = crate::save_copy::Gate::new();
    let (mut saving, fake) = crate::save_new::fake_app(vec![crate::save_new::PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut saving, false)?;
    saving.paste("id:note-editor", &nsh_core::PasteEvent::new("body"))?;
    crate::save_new::save_path(&mut saving, crate::save_new::VALID_PATH)?;
    saving.press("id:note-save")?;
    saving.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    saving.press_key("mod+shift+p")?;
    assert_no_palette(&saving)?;
    assert!(present(&saving, "id:note-save-running")?);
    gate.release();
    saving.wait_for("id:note-save-status")?;

    let gate = crate::save_copy::Gate::new();
    let (mut copy, fake) = crate::save_copy::fake_app(vec![crate::save_copy::PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut copy, false)?;
    copy.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    copy.on_pick_save_path(Some(std::path::PathBuf::from(crate::save_new::VALID_PATH)))?;
    copy.press("id:note-save-copy")?;
    copy.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    copy.press_key("mod+shift+p")?;
    assert_no_palette(&copy)?;
    assert!(present(&copy, "id:note-save-copy-running")?);
    gate.release();
    copy.wait_for("id:note-save-copy-status")?;
    Ok(())
}

#[test]
fn system_window_close_drops_palette_before_review_without_focus_restore() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    open_palette(&mut app)?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_no_palette(&app)?;
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn save_pending_precedes_ime_pending_and_preserves_running_feedback() -> Result<(), String> {
    let gate = crate::save_copy::Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_new::PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = crate::save_copy::ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("body"))?;
    crate::save_new::save_path(&mut app, crate::save_new::VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.compose("id:note-editor", "ni")?;
    let status_before = view_text(&app, "id:bootstrap-status");
    app.press_key("mod+shift+p")?;
    assert_no_palette(&app)?;
    assert!(present(&app, "id:note-save-running")?);
    assert_ne!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&app, "id:bootstrap-status"), status_before);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    gate.release();
    app.wait_for("id:note-save-status")?;
    Ok(())
}

#[test]
fn bound_async_save_command_returns_focus_to_editor() -> Result<(), String> {
    let (mut app, _selected, _existing, _replace) =
        crate::save_existing::start_bound_dirty_app_with_replace(
            vec![crate::save_existing::ExistingStep::Immediate(
                nekooffice_platform::ExistingFileCheckOutcome::MatchesBaseline,
            )],
            vec![crate::save_existing::ReplaceStep::Immediate(
                nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome::Replaced {
                    baseline: crate::save_existing::fresh_baseline("palette-save-focus"),
                },
            )],
        )?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "save")?;
    app.press_key("enter")?;
    crate::save_new::wait_save_status(&mut app, crate::save_existing::REPLACE_SAVED)?;
    assert_eq!(editor_text(&app), "changed");
    app.press_key("q")?;
    assert_eq!(editor_text(&app), "changedq");
    Ok(())
}

#[test]
fn immediate_save_refusal_returns_focus_to_editor() -> Result<(), String> {
    let mut app = start_with_open_ticket_seed(u64::MAX)?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "save")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TICKET_EXHAUSTED)?;
    assert_eq!(editor_text(&app), "");
    app.press_key("q")?;
    assert_eq!(editor_text(&app), "q");
    Ok(())
}
