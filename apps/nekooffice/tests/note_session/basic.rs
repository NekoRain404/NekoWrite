use super::*;
use nsh_core::PasteEvent;

const HOME_NOTICE: &str = "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Disk sessions only check the file when they save and never overwrite it; use Save a copy to create a new file.";
const TEMPLATES_NOTICE: &str = "Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home.";
const CLEAN: &str = "No unsaved changes (memory only; not saved)";
const DIRTY: &str = "Unsaved changes — memory only, not saved";
const COMPOSING: &str = "Composition pending (preedit is not document text)";
const IME_PENDING: &str = "Finish (Enter) or cancel (Esc) the input method composition first.";

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

#[test]
fn home_and_templates_keep_old_placeholders_and_append_exact_note_copy() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:page-title"), "Home");
    assert_eq!(
        view_text(&app, "id:page-body"),
        "NKO-100 bootstrap placeholder for Home — the NKO-101 Home shell is not wired yet."
    );
    assert!(app.screen().texts().contains(&HOME_NOTICE));
    assert_eq!(view_text(&app, "id:note-home-notice"), HOME_NOTICE);
    assert!(present(&app, "id:note-tabs")?);
    assert!(present(&app, "id:note-home-new-md")?);
    assert!(present(&app, "id:note-home-new-mdx")?);
    assert!(present(&app, "id:note-home-open-disk-file")?);
    assert_eq!(view_text(&app, "id:note-home-new-md"), "New Markdown (.md)");
    assert_eq!(
        view_text(&app, "id:note-home-new-mdx"),
        "New Markdown (.mdx)"
    );
    assert!(!present(&app, "id:note-templates-notice")?);

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert_eq!(view_text(&app, "id:page-title"), "Templates");
    assert_eq!(
        view_text(&app, "id:page-body"),
        "NKO-100 bootstrap placeholder for Templates — the NKO-101 Templates shell is not wired yet."
    );
    assert!(present(&app, "id:note-tabs")?);
    wait_text(&mut app, "id:note-templates-notice", TEMPLATES_NOTICE)?;
    assert!(!present(&app, "id:page-home")?);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:note-tabs")?);
    assert!(!present(&app, "id:note-templates-notice")?);
    Ok(())
}

#[test]
fn new_md_and_mdx_start_empty_without_frontmatter_and_exact_clean_state() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert!(present(&app, "id:note-memory-source-title")?);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Memory source (not saved)"
    );
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    assert!(!present(&app, "id:note-save-reason")?);
    assert!(app.screen().enabled("id:note-save")?);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        "Save…"
    );
    let editor_node = app
        .screen()
        .accessibility(Some("id:note-editor"))?
        .expect("editor node");
    assert_eq!(editor_node.name, "Markdown source");
    assert!(editor_node.multiline);
    assert!(
        app.screen().matches("text:Type Markdown source…")?,
        "editor placeholder should be present"
    );

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:note-tab-1")?);
    app.press("id:note-home-new-mdx")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MDX");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    Ok(())
}

#[test]
fn source_input_is_literal_body_and_dirty_status_tracks_docs_revision() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    let frontmatter_shaped = "---\ntitle: x\n---\nbody\n";
    paste(&mut app, frontmatter_shaped)?;
    assert_eq!(editor_text(&app), frontmatter_shaped);
    assert!(has_text(&app, frontmatter_shaped));
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    app.type_text("id:note-editor", "x")?;
    let extended = format!("{frontmatter_shaped}x");
    assert_eq!(editor_text(&app), extended);
    assert_eq!(memory_source(&app), extended);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");

    app.clear("id:note-editor")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn same_value_change_does_not_increment_revision() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.type_text("id:note-editor", "x")?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    app.press_key("mod+a")?;
    app.type_text("id:note-editor", "x")?;
    assert_eq!(editor_text(&app), "x");
    assert_eq!(memory_source(&app), "x");
    assert_eq!(
        view_text(&app, "id:note-revision"),
        "Revision 1",
        "same-value onChange must not call docs edit"
    );
    Ok(())
}

#[test]
fn home_templates_roundtrip_preserves_identity_body_and_dirty() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "alpha\n")?;
    let rev = view_text(&app, "id:note-revision");
    let dirty = view_text(&app, "id:note-dirty-status");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:note-tabs")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(present(&app, "id:note-tabs")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(
        view_text(&app, "id:note-templates-notice"),
        TEMPLATES_NOTICE
    );

    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "alpha\n");
    assert!(has_text(&app, "alpha\n"));
    assert_eq!(memory_source(&app), "alpha");
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), dirty);
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    Ok(())
}

#[test]
fn composition_preedit_stays_out_of_body_memory_revision_and_commits_once() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "Hello")?;
    let before_rev = view_text(&app, "id:note-revision");
    let before_memory = memory_source(&app);
    assert_eq!(before_rev, "Revision 1");

    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&app, "id:note-revision"), before_rev);
    assert_eq!(editor_text(&app), "Hello");
    assert_eq!(memory_source(&app), before_memory);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •…");

    app.press_key("enter")?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(editor_text(&app), "Helloni");
    assert_eq!(memory_source(&app), "Helloni");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");

    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •…");
    app.compose("id:note-editor", "")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(editor_text(&app), "Helloni");
    assert_eq!(memory_source(&app), "Helloni");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn ime_pending_blocks_switch_navigation_close_and_window_close() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, true)?; // tab 1 MDX
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?; // tab 2 MD active
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    app.compose("id:note-editor", "ni")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD…");
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");

    app.press("id:note-tab-1")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);

    app.press("id:command-templates")?;
    assert!(!present(&app, "id:page-templates")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    app.press("id:command-home")?;
    assert!(!present(&app, "id:page-home")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);

    app.press("id:note-tab-close-2")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");

    app.press_window_close("main")?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:bootstrap-status"), IME_PENDING);
    assert_eq!(view_text(&app, "id:note-dirty-status"), COMPOSING);

    app.compose("id:note-editor", "")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    assert_eq!(editor_text(&app), "");
    Ok(())
}

#[test]
fn same_title_notes_use_clean_distinct_numbers_and_closed_numbers_are_not_reused()
-> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    paste(&mut app, "two")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD •");

    // Closing the clean background tab keeps the active document and number.
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD •");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "two");
    assert_eq!(memory_source(&app), "two");

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    assert_eq!(view_text(&app, "id:note-tab-3"), "#3 Untitled MDX");
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn docs_rejected_edit_restores_control_shows_edit_error_and_keeps_revision() -> Result<(), String> {
    let mut app = start_with_edit_refusal()?;
    new_note(&mut app, false)?;
    app.type_text("id:note-editor", "x")?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(memory_source(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    wait_text(
        &mut app,
        "id:note-edit-error",
        "Edit rejected; the source was restored to the last accepted memory text.",
    )?;

    app.type_text("id:note-editor", "x")?;
    assert_eq!(editor_text(&app), "x");
    assert_eq!(memory_source(&app), "x");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-edit-error")?);
    Ok(())
}

#[test]
fn seeded_sequence_or_display_overflow_shows_note_new_failed_without_a_tab() -> Result<(), String> {
    for (documents, displays) in [(u64::MAX, 0), (0, u64::MAX)] {
        let mut app = start_with_note_seed(documents, displays)?;
        app.wait_for("id:page-home")?;
        app.press("id:note-home-new-md")?;
        app.wait_for("id:note-new-failed")?;
        assert_eq!(
            view_text(&app, "id:note-new-failed"),
            "Could not open a new memory tab: the in-memory document sequence is exhausted."
        );
        assert!(!present(&app, "id:note-editor")?);
        assert!(!present(&app, "id:note-tab-1")?);
    }
    Ok(())
}
