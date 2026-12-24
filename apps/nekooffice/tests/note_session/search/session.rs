use super::super::*;
use std::ffi::OsStr;

use nekooffice_migration::escape_inventory_display;
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::PasteEvent;

use crate::new_shortcut::{RECONCILING, go_home, go_templates, wait_title};

fn open_named(app: &mut Headless, name: &str, body: &str) -> Result<(), String> {
    crate::save_copy::open_copy(app, name, body)
}

fn open_search(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    Ok(())
}

fn search_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-search-input")
        .expect("input")
        .unwrap_or("")
        .to_owned()
}

fn type_query(app: &mut Headless, query: &str) -> Result<(), String> {
    app.type_text("id:note-search-input", query)
}

fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

#[test]
fn activation_reuses_tab_semantics_keeps_overlay_query_and_document_state() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "alpha.md", "needle alpha")?;
    paste_editor(&mut app, " more")?;
    let alpha_body = "needle alpha more";
    let alpha_revision = view_text(&app, "id:note-revision");
    let alpha_dirty = view_text(&app, "id:note-dirty-status");
    let undo_alpha = app.screen().enabled("id:note-undo")?;
    let redo_alpha = app.screen().enabled("id:note-redo")?;
    assert_eq!(editor_text(&app), alpha_body);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 alpha.md •");

    go_home(&mut app)?;
    open_named(&mut app, "beta.mdx", "needle beta")?;
    paste_editor(&mut app, " tail")?;
    let beta_body = "needle beta tail";
    let beta_revision = view_text(&app, "id:note-revision");
    assert_eq!(editor_text(&app), beta_body);
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 beta.mdx •");

    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 alpha.md"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-snippet-1"),
        alpha_body
    );
    assert!(!view_text(&app, "id:note-search-result-title-1").contains('•'));
    assert_eq!(
        view_text(&app, "id:note-search-result-title-2"),
        "#2 beta.mdx"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-search-result-1"))?
            .expect("row")
            .name,
        format!("#1 alpha.md; Line 1; {alpha_body}")
    );

    app.press_key("enter")?;
    wait_title(&mut app, "alpha.md")?;
    assert_eq!(editor_text(&app), alpha_body);
    assert_eq!(view_text(&app, "id:note-revision"), alpha_revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), alpha_dirty);
    assert_eq!(app.screen().enabled("id:note-undo")?, undo_alpha);
    assert_eq!(app.screen().enabled("id:note-redo")?, redo_alpha);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 alpha.md •");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 beta.mdx •");
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    assert_eq!(
        view_text(&app, "id:note-revision"),
        alpha_revision,
        "activation must not edit the target"
    );
    let _ = beta_revision;

    // Overlay focus is on the input after activation, not the editor.
    app.press_key("x")?;
    assert_eq!(search_input(&app), "needlex");
    assert_eq!(editor_text(&app), alpha_body);
    assert!(present(&app, "id:note-search-no-results")?);

    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("z")?;
    assert_eq!(editor_text(&app), "needle alpha morez");
    Ok(())
}

#[test]
fn click_activation_keeps_overlay_and_query_and_focus_returns_to_input() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle one")?;
    go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle two")?;
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    app.press_key("enter")?;
    wait_title(&mut app, "two.md")?;
    // Clicking row 1 must activate #1 and keep the selected row (2).
    app.press("id:note-search-result-1")?;
    wait_title(&mut app, "one.md")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    app.press_key("q")?;
    assert_eq!(search_input(&app), "needleq");
    Ok(())
}

#[test]
fn same_active_activation_clears_save_feedback_and_status_while_reconciling() -> Result<(), String>
{
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "alpha.md", "needle body")?;
    paste_editor(&mut app, " extra")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    assert!(present(&app, "id:note-save-error")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 alpha.md • ?");
    let revision = view_text(&app, "id:note-revision");
    assert_eq!(fake.call_count(), 1);

    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 alpha.md"
    );
    app.press_key("enter")?;
    assert!(!present(&app, "id:note-save-error")?);
    assert!(!present(&app, "id:note-save-status")?);
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(editor_text(&app), "needle body extra");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 alpha.md • ?");
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn background_reconciling_activation_keeps_overlay_lock_and_target_state() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "locked.md", "needle locked")?;
    paste_editor(&mut app, " extra")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::UNKNOWN)?;
    let revision = view_text(&app, "id:note-revision");
    let dirty = view_text(&app, "id:note-dirty-status");
    assert_eq!(dirty, RECONCILING);
    assert_eq!(fake.call_count(), 1);

    app.press_key("mod+n")?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    assert_eq!(editor_text(&app), "");

    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 locked.md"
    );
    app.press_key("enter")?;
    wait_title(&mut app, "locked.md")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(editor_text(&app), "needle locked extra");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 locked.md • ?");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn escaped_title_has_no_status_markers_in_result_rows() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    crate::rename::begin_rename(&mut app)?;
    let raw = "A\\bad\u{0001}\u{202E}";
    let escaped = escape_inventory_display(OsStr::new(raw));
    crate::rename::set_rename_text(&mut app, raw)?;
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    paste_editor(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), format!("#1 {escaped} •"));
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        format!("#1 {escaped}")
    );
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    Ok(())
}

#[test]
fn templates_and_home_open_search_and_activation_switches_to_document() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_search(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    app.press_key("h")?;
    assert_eq!(search_input(&app), "h");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert!(present(&app, "id:page-home")?);

    go_templates(&mut app)?;
    open_search(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    app.press_key("t")?;
    assert_eq!(search_input(&app), "t");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert!(present(&app, "id:page-templates")?);

    // Open a document from Templates; search can activate it and restore focus.
    crate::new_shortcut::go_home(&mut app)?;
    open_named(&mut app, "from-home.md", "needle from home")?;
    go_templates(&mut app)?;
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    app.press_key("enter")?;
    wait_title(&mut app, "from-home.md")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "needle from homex");
    Ok(())
}

#[test]
fn escape_after_search_close_is_left_to_editor() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "body")?;
    open_search(&mut app)?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.compose("id:note-editor", "ni")?;
    let revision = view_text(&app, "id:note-revision");
    app.press_key("escape")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.compose("id:note-editor", "")?;
    assert_eq!(editor_text(&app), "body");
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "bodyx");
    Ok(())
}

#[test]
fn templates_escape_restores_route_focus_for_keyboard_activation() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    go_templates(&mut app)?;
    open_search(&mut app)?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    // Fallback focuses the current Templates route button; Shift+Tab goes
    // to Home and Enter activates Home.
    app.press_key("shift+tab")?;
    app.press_key("enter")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn search_open_type_close_preserves_document_and_saved_feedback() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::Created,
    )])?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "needle body")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_status(&mut app, crate::save_new::SAVED_STATUS)?;
    let revision = view_text(&app, "id:note-revision");
    let dirty = view_text(&app, "id:note-dirty-status");
    let save_label = view_text(&app, "id:note-save");
    let save_enabled = app.screen().enabled("id:note-save")?;
    let status = view_text(&app, "id:note-save-status");
    let tab = view_text(&app, "id:note-tab-1");
    let editor = editor_text(&app);
    let memory = memory_source(&app);
    assert_eq!(fake.call_count(), 1);

    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    assert_eq!(editor_text(&app), editor);
    assert_eq!(memory_source(&app), memory);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-dirty-status"), dirty);
    assert_eq!(view_text(&app, "id:note-save"), save_label);
    assert_eq!(app.screen().enabled("id:note-save")?, save_enabled);
    assert_eq!(view_text(&app, "id:note-save-status"), status);
    assert_eq!(view_text(&app, "id:note-tab-1"), tab);
    assert_eq!(fake.call_count(), 1);
    Ok(())
}

#[test]
fn disk_opened_tab_is_searchable_without_extra_reads_or_writes() -> Result<(), String> {
    let dir = crate::open_disk::unique_dir();
    let (path, snapshot) = crate::open_disk::fixture_snapshot(&dir, "disk.md", b"disk needle");
    let parts = crate::open_disk::start_disk_app(
        vec![crate::open_disk::ReadStep::Immediate(
            nekooffice_platform::SelectedFileReadOutcome::Read(snapshot),
        )],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    crate::open_disk::open_disk(&mut app, &path)?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "disk.md");
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 disk.md"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-position-1"),
        "Line 1"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-snippet-1"),
        "disk needle"
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(parts.existing.call_count(), 0);
    assert_eq!(parts.replace.call_count(), 0);
    Ok(())
}
