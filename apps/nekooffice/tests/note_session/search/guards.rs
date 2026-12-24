use super::super::*;
use std::time::Duration;

use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

use crate::new_shortcut::{IME_PENDING, go_home, go_templates, wait_title};
use crate::open_disk::{
    FakeReadPort, ReadStep, click_disk_open, fixture_snapshot, start_disk_app, unique_dir,
};
use crate::rename::{begin_rename, rename_text, set_rename_text};
use crate::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop, VALID_PATH};
use crate::save_existing::{FakeExistingPort, FakeReplacePort};

const COMPOSING: &str = "Composition pending (preedit is not document text)";

fn ctrl_k(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+k")
}

fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn open_search(app: &mut Headless) -> Result<(), String> {
    ctrl_k(app)?;
    app.wait_for("id:note-search-overlay")
}

fn assert_no_search(app: &Headless) -> Result<(), String> {
    assert!(!present(app, "id:note-search-overlay")?);
    assert!(!present(app, "id:note-search-input")?);
    Ok(())
}

fn open_named(app: &mut Headless, name: &str, body: &str) -> Result<(), String> {
    crate::save_copy::open_copy(app, name, body)
}

#[test]
fn prompt_blocks_ctrl_k_and_preserves_prompt_body_revision() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let title = view_text(&app, "id:note-close-prompt-title");
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), title);
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_no_search(&app)?;
    open_search(&mut app)?;
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn save_worker_pending_blocks_without_losing_running_feedback() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert_eq!(
        view_text(&app, "id:note-save-running"),
        crate::save_new::SAVE_RUNNING
    );
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(fake.call_count(), 1);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    gate.release();
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    Ok(())
}

#[test]
fn memory_open_pending_blocks_and_preserves_late_pick() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-open-pending")?);
    assert!(app.pending_pick().is_some());
    assert!(!present(&app, "id:note-tab-1")?);
    app.answer_pick(vec![PickedFile::new(
        "late.md",
        "text/markdown",
        ImageData::new(b"late".to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 late.md");
    assert_eq!(editor_text(&app), "late");
    assert_no_search(&app)?;
    Ok(())
}

#[test]
fn disk_reading_pending_blocks_and_preserves_late_result() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "disk.md", b"disk body");
    let gate = Gate::new();
    let parts = start_disk_app(
        vec![ReadStep::Blocked {
            gate: gate.clone(),
            outcome: nekooffice_platform::SelectedFileReadOutcome::Read(snapshot),
        }],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    click_disk_open(&mut app, &path)?;
    app.wait_for("id:note-open-reading")?;
    assert!(parts.read.wait_calls(1, Duration::from_secs(5)));
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-open-reading")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(parts.read.call_count(), 1);
    gate.release();
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 disk.md");
    assert_eq!(editor_text(&app), "disk body");
    assert_no_search(&app)?;
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(parts.existing.call_count(), 0);
    assert_eq!(parts.replace.call_count(), 0);
    Ok(())
}

#[test]
fn save_copy_pending_blocks_without_cancelling_or_editing() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_copy::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft")?;
    app.on_pick_save_path(Some(std::path::PathBuf::from(VALID_PATH)))?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-save-copy-running")?);
    assert_eq!(fake.call_count(), 1);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    gate.release();
    app.wait_for("id:note-save-copy-status")?;
    assert_no_search(&app)?;
    Ok(())
}

#[test]
fn visible_location_and_settings_panels_block_ctrl_k() -> Result<(), String> {
    let mut location = start_headless()?;
    location.wait_for("id:page-home")?;
    location.press("id:check-data-locations")?;
    location.wait_for("id:data-location-panel")?;
    ctrl_k(&mut location)?;
    assert_no_search(&location)?;
    assert!(present(&location, "id:data-location-panel")?);
    location.press("id:data-location-close")?;
    location.wait_for("id:page-home")?;
    open_search(&mut location)?;
    location.press_key("escape")?;
    location.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    let mut settings = start_headless()?;
    settings.wait_for("id:page-home")?;
    settings.press("id:settings-open")?;
    settings.wait_for("id:settings-panel")?;
    ctrl_k(&mut settings)?;
    assert_no_search(&settings)?;
    assert!(present(&settings, "id:settings-panel")?);
    settings.press("id:settings-close")?;
    settings.wait_for_gone("id:settings-panel", Duration::from_secs(2))?;
    open_search(&mut settings)?;
    settings.press_key("escape")?;
    settings.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn hidden_stale_home_panel_on_document_does_not_block_search() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    go_home(&mut app)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:data-location-panel")?);
    open_search(&mut app)?;
    assert!(present(&app, "id:note-search-overlay")?);
    Ok(())
}

#[test]
fn editor_ime_pending_blocks_writes_status_and_preserves_preedit() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "base")?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    app.compose("id:note-editor", "")?;
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    open_search(&mut app)?;
    assert_eq!(editor_text(&app), "base");
    Ok(())
}

#[test]
fn save_pending_precedes_ime_pending_without_writing_ime_status() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "body")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.compose("id:note-editor", "ni")?;
    let status_before = view_text(&app, "id:bootstrap-status");
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-save-running")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), status_before);
    assert_ne!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(editor_text(&app), "body");
    assert!(!fake.calls()[0].cancel.is_cancelled());
    gate.release();
    app.wait_for("id:note-save-status")?;
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn rename_form_open_and_composing_blocks_silently() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "old body")?;
    let revision = view_text(&app, "id:note-revision");
    begin_rename(&mut app)?;
    set_rename_text(&mut app, "Pending title")?;
    let status_before = view_text(&app, "id:bootstrap-status");
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-rename-input")?);
    assert_eq!(rename_text(&app), "Pending title");
    assert_eq!(editor_text(&app), "old body");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(view_text(&app, "id:bootstrap-status"), status_before);

    app.compose("id:note-rename-input", "ni")?;
    ctrl_k(&mut app)?;
    assert_no_search(&app)?;
    assert!(present(&app, "id:note-rename-input")?);
    assert_eq!(rename_text(&app), "Pending title");
    assert_eq!(view_text(&app, "id:bootstrap-status"), status_before);
    app.compose("id:note-rename-input", "")?;
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    open_search(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    Ok(())
}

#[test]
fn reconciling_does_not_block_search() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "needle unknown")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD • ?");
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 Untitled MD"
    );
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn lease_busy_has_no_independent_gate_for_search() -> Result<(), String> {
    let gate = Gate::new();
    let (mut app, fake) = crate::save_copy::fake_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft needle")?;
    app.on_pick_save_path(Some(std::path::PathBuf::from(VALID_PATH)))?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    go_home(&mut app)?;
    assert!(!present(&app, "id:note-save-copy-running")?);
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 Untitled MD"
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(fake.call_count(), 1);
    gate.release();
    Ok(())
}

#[test]
fn zero_ports_lease_and_io_during_search() -> Result<(), String> {
    let selected = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let existing = FakeExistingPort::new(Vec::new());
    let replace = FakeReplacePort::new(Vec::new());
    let read = FakeReadPort::new(Vec::new());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(selected.clone()))
        .with_existing_file_port(Arc::new(existing.clone()))
        .with_existing_file_replace_port(Arc::new(replace.clone()))
        .with_selected_file_read_port(Arc::new(read.clone()));
    let mut app = start_with_props(props)?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle alpha")?;
    paste_editor(&mut app, " more")?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    app.press_key("down")?;
    app.press_key("up")?;
    app.press_key("enter")?;
    app.press("id:note-search-clear")?;
    app.type_text("id:note-search-input", "needle")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(selected.call_count(), 0);
    assert_eq!(existing.call_count(), 0);
    assert_eq!(replace.call_count(), 0);
    assert_eq!(read.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    assert_eq!(editor_text(&app), "needle alpha more");

    // Lease is free immediately after search: Save writes through the port.
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    assert_eq!(selected.call_count(), 1);
    assert_eq!(selected.calls()[0].bytes, b"needle alpha more");
    assert_eq!(existing.call_count(), 0);
    assert_eq!(replace.call_count(), 0);
    assert_eq!(read.call_count(), 0);
    Ok(())
}

#[test]
fn search_shortcuts_are_suppressed_while_open() -> Result<(), String> {
    let (mut app, fake) =
        crate::save_new::fake_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle one")?;
    go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle two")?;
    crate::save_new::save_path(&mut app, VALID_PATH)?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 one.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 two.md");
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(fake.call_count(), 0);

    for keys in ["mod+n", "mod+s", "mod+w", "mod+tab", "mod+shift+tab"] {
        app.press_key(keys)?;
        assert!(present(&app, "id:note-search-overlay")?, "{keys}");
        assert_eq!(search_input(&app), "needle", "{keys}");
        assert_eq!(
            view_text(&app, "id:note-search-count"),
            "2 matches",
            "{keys}"
        );
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 one.md", "{keys}");
        assert_eq!(view_text(&app, "id:note-tab-2"), "#2 two.md", "{keys}");
        assert!(!present(&app, "id:note-tab-3")?, "{keys}");
        assert!(!present(&app, "id:note-close-prompt")?, "{keys}");
        assert_eq!(view_text(&app, "id:note-doc-title"), "two.md", "{keys}");
        assert_eq!(editor_text(&app), "needle two", "{keys}");
        assert_eq!(fake.call_count(), 0, "{keys}");
        assert!(!present(&app, "id:note-save-running")?, "{keys}");
    }

    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("mod+tab")?;
    wait_title(&mut app, "one.md")?;
    Ok(())
}

#[test]
fn system_window_close_closes_search_before_prompt_without_leaving_query() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "draft needle")?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    assert!(!present(&app, "id:note-search-input")?);
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    assert_eq!(editor_text(&app), "draft needle");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-search-overlay")?);

    open_search(&mut app)?;
    assert_eq!(search_input(&app), "");
    assert!(!present(&app, "id:note-search-results")?);
    assert!(!present(&app, "id:note-search-count")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    // System close also clears an active search composition before prompting.
    app.type_text("id:note-search-input", "draft")?;
    app.compose("id:note-search-input", "ni")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    open_search(&mut app)?;
    assert_eq!(search_input(&app), "");
    Ok(())
}

#[test]
fn zero_tabs_home_templates_and_home_panel_are_covered() -> Result<(), String> {
    let mut templates = start_headless()?;
    templates.wait_for("id:page-home")?;
    go_templates(&mut templates)?;
    open_search(&mut templates)?;
    assert_eq!(
        view_text(&templates, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    templates.press_key("escape")?;
    templates.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert!(present(&templates, "id:page-templates")?);

    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    open_search(&mut home)?;
    assert_eq!(
        view_text(&home, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    assert!(!present(&home, "id:note-search-count")?);
    assert!(!present(&home, "id:note-search-no-results")?);
    Ok(())
}

fn search_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-search-input")
        .expect("input")
        .unwrap_or("")
        .to_owned()
}
