use super::*;
use nekooffice_app::note::{NoteError, NoteKind, NoteSeed, NoteSession};
use nsh_core::picker::{Pick, PickedFile};
use nsh_core::{ImageData, PasteEvent};

const CLEAN: &str = "No unsaved changes (memory only; not saved)";
const DIRTY: &str = "Unsaved changes — memory only, not saved";
const SAVE_CLOSE_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
const OPEN_LABEL: &str = "Open Markdown file (memory only)…";
const OPEN_PENDING: &str = "Waiting for a file selection…";
const OPEN_CANCELLED: &str = "No file was selected; no tab was added.";
const OPEN_COPY: &str = "Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.";
const TOO_LARGE: &str =
    "The selected file is larger than the 8 MiB memory-only limit; no tab was opened.";
const BAD_EXTENSION: &str = "The selected file is not a .md or .mdx file; no tab was opened.";
const BAD_TEXT: &str = "The selected file is not valid UTF-8 text; no tab was opened.";
const SEQUENCE_EXHAUSTED: &str =
    "Could not open a new memory tab: the in-memory document sequence is exhausted.";
const TICKET_EXHAUSTED: &str = "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.";

fn start_open_app(
    ticket_seed: Option<u64>,
    note_seed: Option<(u64, u64)>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe);
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    if let Some((documents, displays)) = note_seed {
        props = props.with_note_sequence_seed(documents, displays);
    }
    let mut app = start_with_props(props)?;
    app.answer_picks_myself();
    Ok(app)
}

fn picked(name: &str, bytes: &[u8]) -> PickedFile {
    PickedFile::new(name, "text/markdown", ImageData::new(bytes.to_vec()))
}

fn picked_text(name: &str, text: &str) -> PickedFile {
    picked(name, text.as_bytes())
}

fn begin_pick(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    Ok(())
}

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    assert!(
        layout.bounds.size.width.0 > 0.0 && layout.bounds.size.height.0 > 0.0,
        "{selector} must have nonzero bounds: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must stay inside 960x640: {bounds:?}"
    );
    Ok(())
}

#[test]
fn home_open_button_and_updated_notices_are_exact() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-home-open-file"), OPEN_LABEL);
    assert_eq!(
        view_text(&app, "id:note-home-notice"),
        "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Disk sessions only check the file when they save and never overwrite it; use Save a copy to create a new file."
    );
    assert!(present(&app, "id:note-home-new-md")?);
    assert!(present(&app, "id:note-home-new-mdx")?);
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-open-error")?);
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert_eq!(
        view_text(&app, "id:note-templates-notice"),
        "Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home."
    );
    Ok(())
}

#[test]
fn pick_request_is_single_markdown_bounded_and_pending_buttons_are_disabled() -> Result<(), String>
{
    let mut app = start_open_app(None, None)?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    assert_eq!(view_text(&app, "id:note-open-pending"), OPEN_PENDING);
    assert_eq!(view_text(&app, "id:note-home-open-file"), OPEN_LABEL);
    assert!(!app.screen().enabled("id:note-home-open-file")?);
    assert!(!app.screen().enabled("id:note-home-new-md")?);
    assert!(!app.screen().enabled("id:note-home-new-mdx")?);
    match app.pending_pick() {
        Some(Pick::Files(request)) => {
            assert_eq!(request.limit, 1);
            assert!(!request.multiple());
            assert!(!request.folder);
            assert_eq!(request.max_size, Some(8_388_608));
            assert_eq!(request.size_limit(), 8_388_608);
            assert_eq!(request.filters.len(), 1);
            assert_eq!(request.filters[0].name, "Markdown");
            assert_eq!(request.filters[0].extensions, vec!["md", "mdx"]);
        }
        other => return Err(format!("expected one file pick request, got {other:?}")),
    }
    assert_eq!(app.picks().len(), 1);
    let _ = app.press("id:note-home-open-file");
    assert_eq!(app.picks().len(), 1, "repeat click starts no second picker");
    assert!(app.pending_pick().is_some());
    let _ = app.press("id:note-home-new-md");
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-open-pending")?);
    assert!(app.pending_pick().is_some());

    app.answer_pick(Vec::new())?;
    wait_text(&mut app, "id:note-open-status", OPEN_CANCELLED)?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-file")?);
    begin_pick(&mut app)?;
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn opening_md_creates_clean_copy_with_exact_notice_save_disabled_and_visible_layout()
-> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked_text("notes.md", "# Hello\n")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 notes.md");
    assert_eq!(view_text(&app, "id:note-doc-title"), "notes.md");
    assert_eq!(editor_text(&app), "# Hello\n");
    assert!(has_text(&app, "# Hello\n"));
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-home-open-file")?);
    for selector in [
        "id:note-editor",
        "id:note-open-copy-notice",
        "id:note-memory-source-title",
        "id:note-memory-source",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    Ok(())
}

#[test]
fn mdx_uppercase_and_empty_file_open_as_clean_memory_copies() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked_text("Chapter.MDX", "body\n")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Chapter.MDX");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Chapter.MDX");
    assert_eq!(editor_text(&app), "body\n");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked("empty.md", b"")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 empty.md");
    assert_eq!(view_text(&app, "id:note-doc-title"), "empty.md");
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);
    Ok(())
}

#[test]
fn bom_crlf_and_frontmatter_survive_in_source_and_editor_shows_body() -> Result<(), String> {
    let raw = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked("copy.md", raw.as_bytes())])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 copy.md");
    assert_eq!(editor_text(&app), "body\r\n");
    assert!(has_text(&app, raw));
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);
    Ok(())
}

#[test]
fn opened_title_is_escaped_once_in_document_tab_and_close_prompt() -> Result<(), String> {
    let escaped = "bad\\u{202E}\\x01name.md";
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked("dir/bad\u{202E}\u{0001}name.md", b"body")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), escaped);
    assert_eq!(view_text(&app, "id:note-tab-1"), format!("#1 {escaped}"));
    paste(&mut app, "x")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt"),
        format!("Close #1 {escaped}? Unsaved changes will be lost when this tab closes.")
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn cancel_and_each_parse_error_show_exact_copy_and_add_no_tab() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    app.wait_for("id:page-home")?;
    for (file, expected) in [
        (
            PickedFile::too_large("big.md", "text/markdown", 8_388_609),
            TOO_LARGE,
        ),
        (picked("file.txt", b"x"), BAD_EXTENSION),
        (picked("bad.md", b"\xFF\xFE"), BAD_TEXT),
        (picked("nul.md", b"a\0b"), BAD_TEXT),
    ] {
        begin_pick(&mut app)?;
        assert!(
            !present(&app, "id:note-open-error")?,
            "new pick clears the old error"
        );
        app.answer_pick(vec![file])?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-open-pending")?);
        assert!(!present(&app, "id:note-open-status")?);
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(present(&app, "id:page-home")?);
    }
    begin_pick(&mut app)?;
    app.answer_pick(Vec::new())?;
    wait_text(&mut app, "id:note-open-status", OPEN_CANCELLED)?;
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn ticket_seed_exhaustion_fails_closed_without_picker_or_tab() -> Result<(), String> {
    let mut app = start_open_app(Some(u64::MAX), None)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-file")?;
    wait_text(&mut app, "id:note-open-error", TICKET_EXHAUSTED)?;
    assert!(app.pending_pick().is_none());
    assert!(app.picks().is_empty());
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn note_sequence_exhaustion_on_success_shows_exact_error_and_adds_no_tab() -> Result<(), String> {
    for (documents, displays) in [(u64::MAX, 0), (0, u64::MAX)] {
        let mut app = start_open_app(None, Some((documents, displays)))?;
        begin_pick(&mut app)?;
        app.answer_pick(vec![picked_text("ok.md", "body")])?;
        wait_text(&mut app, "id:note-open-error", SEQUENCE_EXHAUSTED)?;
        assert!(!present(&app, "id:note-open-pending")?);
        assert!(!present(&app, "id:note-open-status")?);
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(present(&app, "id:page-home")?);
    }
    Ok(())
}

#[test]
fn prompt_blocks_open_and_pending_picker_is_invalidated_by_prompt() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!app.screen().enabled("id:note-home-open-file")?);
    let _ = app.press("id:note-home-open-file");
    assert!(app.pending_pick().is_none());
    assert!(app.picks().is_empty());
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(present(&app, "id:note-tab-1")?);

    begin_pick(&mut app)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "draft");
    Ok(())
}

#[test]
fn navigation_and_panel_open_silently_drop_late_picker_results() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(present(&app, "id:page-templates")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);

    let mut panel = start_open_app(None, None)?;
    begin_pick(&mut panel)?;
    panel.press("id:check-data-locations")?;
    panel.wait_for("id:data-location-panel")?;
    assert!(!present(&panel, "id:note-open-pending")?);
    panel.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(present(&panel, "id:data-location-panel")?);
    assert!(!present(&panel, "id:note-tab-1")?);
    assert!(!present(&panel, "id:note-open-error")?);
    assert!(!present(&panel, "id:note-open-status")?);
    Ok(())
}

#[test]
fn tab_switch_and_close_invalidate_pending_picker() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    new_note(&mut app, false)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn window_close_priority_and_clean_window_close_invalidate_pending_picker() -> Result<(), String> {
    let mut dirty = start_open_app(None, None)?;
    new_note(&mut dirty, false)?;
    paste(&mut dirty, "draft")?;
    dirty.press("id:command-home")?;
    dirty.wait_for("id:page-home")?;
    begin_pick(&mut dirty)?;
    dirty.press_window_close("main")?;
    dirty.wait_for("id:note-close-prompt")?;
    assert!(!present(&dirty, "id:note-open-pending")?);
    dirty.answer_pick(vec![picked_text("late.md", "late")])?;
    assert!(present(&dirty, "id:note-close-prompt")?);
    assert!(!present(&dirty, "id:note-tab-2")?);
    assert_eq!(view_text(&dirty, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&dirty, "id:note-open-error")?);
    assert!(!present(&dirty, "id:note-open-status")?);
    dirty.press("id:note-close-cancel")?;
    dirty.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(dirty.window_ids()?.contains(&"main".to_owned()));
    dirty.press("id:note-tab-1")?;
    dirty.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&dirty), "draft");

    let mut empty = start_open_app(None, None)?;
    begin_pick(&mut empty)?;
    empty.press_window_close("main")?;
    wait_until(
        &mut empty,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "empty window to close",
    )?;
    assert!(!empty.window_ids()?.contains(&"main".to_owned()));
    assert!(empty.quit());
    let _ = empty.answer_pick(vec![picked_text("late.md", "late")]);
    assert!(!empty.window_ids()?.contains(&"main".to_owned()));

    let mut clean = start_open_app(None, None)?;
    new_note(&mut clean, false)?;
    clean.press("id:command-home")?;
    clean.wait_for("id:page-home")?;
    begin_pick(&mut clean)?;
    clean.press_window_close("main")?;
    wait_until(
        &mut clean,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "clean window to close",
    )?;
    assert!(!clean.window_ids()?.contains(&"main".to_owned()));
    assert!(clean.quit());
    Ok(())
}

#[test]
fn duplicate_names_get_distinct_numbers_and_copy_notice_switches_with_active_tab()
-> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked_text("same.md", "first")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same.md");
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked_text("same.md", "second")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 same.md");
    assert_eq!(editor_text(&app), "second");
    assert_eq!(memory_source(&app), "second");
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-tab-3"), "#3 Untitled MD");
    assert!(!present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);
    assert_eq!(editor_text(&app), "first");
    Ok(())
}

#[test]
fn opened_copy_edit_dirty_close_cancel_and_discard_keep_memory_text_and_bytes_unwritten()
-> Result<(), String> {
    let original = b"draft".to_vec();
    let mut app = start_open_app(None, None)?;
    begin_pick(&mut app)?;
    app.answer_pick(vec![picked("notes.md", &original)])?;
    app.wait_for("id:note-editor")?;
    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "draft!");
    assert_eq!(memory_source(&app), "draft!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 notes.md •");
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt"),
        "Close #1 notes.md? Unsaved changes will be lost when this tab closes."
    );
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        SAVE_CLOSE_REASON
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "draft!");
    assert_eq!(memory_source(&app), "draft!");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), OPEN_COPY);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-copy-notice")?);
    assert_eq!(original, b"draft");
    Ok(())
}

#[test]
fn session_open_source_pure_rules_and_copy_flag() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session
        .open_source(
            NoteKind::Mdx,
            "A\\u{202E}.mdx",
            "\u{feff}---\r\nx: y\r\n---\r\nbody",
        )
        .expect("open copy");
    let view = session.view();
    let doc = view.active_doc.expect("active copy");
    assert_eq!(doc.title, "A\\u{202E}.mdx");
    assert_eq!(doc.assembled, "\u{feff}---\r\nx: y\r\n---\r\nbody");
    assert_eq!(doc.body, "body");
    assert!(doc.opened_copy);
    assert_eq!(view.tabs.len(), 1);

    let fresh = session.new_note(NoteKind::Md).expect("new note");
    let view = session.view();
    let new_doc = view.active_doc.expect("new doc");
    assert_eq!(new_doc.open, fresh);
    assert!(!new_doc.opened_copy);

    let generation = session.mount_editor(fresh).expect("mount");
    session
        .composition_started(fresh, generation)
        .expect("composition");
    assert_eq!(
        session.can_begin_open(),
        Err(NoteError::InputPending(fresh))
    );
    assert_eq!(
        session.open_source(NoteKind::Md, "late.md", "late"),
        Err(NoteError::InputPending(fresh))
    );
    let _ = session.composition_ended(fresh, generation, session.pending_token(fresh));

    let mut prompted = NoteSession::new(NoteSeed::default());
    let tab = prompted.new_note(NoteKind::Md).expect("note");
    let generation = prompted.mount_editor(tab).expect("mount");
    prompted
        .edit_from_editor(tab, generation, None, "dirty")
        .expect("edit");
    assert!(matches!(
        prompted.begin_close_tab(tab).expect("close"),
        nekooffice_docs::CloseProgress::Prompt(_)
    ));
    assert_eq!(
        prompted.open_source(NoteKind::Md, "late.md", "late"),
        Err(NoteError::PromptActive)
    );

    let mut exhausted = NoteSession::new(NoteSeed {
        documents: u64::MAX,
        displays: 0,
    });
    assert_eq!(
        exhausted.open_source(NoteKind::Md, "x.md", "x"),
        Err(NoteError::SequenceExhausted)
    );
    assert!(exhausted.view().tabs.is_empty());
    assert_eq!(open, session.view().tabs[0].open);
}

#[test]
fn open_feedback_clears_on_navigation_panel_new_and_close() -> Result<(), String> {
    let mut app = start_open_app(None, None)?;
    app.wait_for("id:page-home")?;
    begin_pick(&mut app)?;
    app.answer_pick(Vec::new())?;
    wait_text(&mut app, "id:note-open-status", OPEN_CANCELLED)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-open-error")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;

    begin_pick(&mut app)?;
    app.answer_pick(vec![picked("bad.txt", b"x")])?;
    wait_text(&mut app, "id:note-open-error", BAD_EXTENSION)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:note-open-error")?);
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-open-error")?);

    begin_pick(&mut app)?;
    app.answer_pick(vec![picked_text("notes.md", "body")])?;
    app.wait_for("id:note-editor")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    assert!(!present(&app, "id:note-open-copy-notice")?);
    app.press("id:note-tab-close-2")?;
    app.wait_for_gone("id:note-tab-2", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-open-error")?);
    Ok(())
}

#[test]
fn ticket_seed_max_minus_one_allows_one_pick_then_exhausts() -> Result<(), String> {
    let mut app = start_open_app(Some(u64::MAX - 1), None)?;
    begin_pick(&mut app)?;
    assert!(app.pending_pick().is_some());
    app.answer_pick(Vec::new())?;
    wait_text(&mut app, "id:note-open-status", OPEN_CANCELLED)?;
    app.press("id:note-home-open-file")?;
    wait_text(&mut app, "id:note-open-error", TICKET_EXHAUSTED)?;
    assert!(app.pending_pick().is_none());
    assert_eq!(app.picks().len(), 1);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}
