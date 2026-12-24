use super::super::*;
use nsh_core::PasteEvent;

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

fn open_named(app: &mut Headless, name: &str, body: &str) -> Result<(), String> {
    crate::save_copy::open_copy(app, name, body)
}

fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

#[test]
fn plain_k_and_type_text_work_and_ctrl_k_never_inserts_literal_k() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press_key("mod+n")?;
    app.wait_for("id:note-editor")?;
    app.type_text("id:note-editor", "")?;
    app.press_key("k")?;
    assert_eq!(editor_text(&app), "k");
    app.press_key("k")?;
    assert_eq!(editor_text(&app), "kk");
    app.type_text("id:note-editor", "k")?;
    assert_eq!(editor_text(&app), "kkk");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");

    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    assert_eq!(editor_text(&app), "kkk");
    assert_eq!(search_input(&app), "");
    app.press_key("k")?;
    assert_eq!(search_input(&app), "k");
    assert_eq!(editor_text(&app), "kkk");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("k")?;
    assert_eq!(editor_text(&app), "kkkk");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 4");
    Ok(())
}

#[test]
fn ctrl_shift_k_is_unbound_and_does_not_open_input_or_edit() -> Result<(), String> {
    let mut home = start_headless()?;
    home.wait_for("id:page-home")?;
    home.press_key("mod+shift+k")?;
    assert!(!present(&home, "id:note-search-overlay")?);
    assert!(present(&home, "id:page-home")?);
    assert!(!present(&home, "id:note-tab-1")?);

    let mut editor = start_headless()?;
    editor.wait_for("id:page-home")?;
    editor.press_key("mod+n")?;
    editor.wait_for("id:note-editor")?;
    paste_editor(&mut editor, "body")?;
    let revision = view_text(&editor, "id:note-revision");
    editor.press_key("mod+shift+k")?;
    assert!(!present(&editor, "id:note-search-overlay")?);
    assert_eq!(editor_text(&editor), "body");
    assert_eq!(view_text(&editor, "id:note-revision"), revision);

    open_search(&mut editor)?;
    editor.type_text("id:note-search-input", "needle")?;
    editor.press_key("mod+shift+k")?;
    assert!(present(&editor, "id:note-search-overlay")?);
    assert_eq!(search_input(&editor), "needle");
    Ok(())
}

#[test]
fn hold_ctrl_k_repeat_keeps_single_overlay_and_no_literal_k() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    app.hold_key("mod+k", 3)?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "");
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    assert_eq!(editor_text(&app), "needle");
    Ok(())
}

#[test]
fn up_down_clamp_selection_and_keep_focus_on_input() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    crate::new_shortcut::go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle")?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    app.press_key("up")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-1")?
            .selected
    );
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-2")?
            .selected
    );
    app.press_key("down")?;
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-2")?
            .selected
    );
    app.press_key("up")?;
    app.press_key("up")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    app.press_key("x")?;
    assert_eq!(search_input(&app), "needlex");
    assert_eq!(editor_text(&app), "needle");
    Ok(())
}

// Headless 0.10.1 has no arrow-key text cursor defaults for inputs, so
// closed pass-through cannot be observed through editor text here; the
// private key-handle probe in note_search.rs checks that Up/Down reach a
// focused view when closed and are consumed when the search is open.
#[test]
fn up_down_when_search_is_closed_leave_editor_and_search_state_unchanged() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press_key("mod+n")?;
    app.wait_for("id:note-editor")?;
    paste_editor(&mut app, "aa\nbb")?;
    let revision = view_text(&app, "id:note-revision");
    app.press_key("up")?;
    app.press_key("down")?;
    assert!(!present(&app, "id:note-search-overlay")?);
    assert_eq!(editor_text(&app), "aa\nbb");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.type_text("id:note-editor", "x")?;
    assert_eq!(editor_text(&app), "aa\nbbx");
    Ok(())
}

#[test]
fn search_open_consumes_up_down_instead_of_editing_editor() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle one")?;
    crate::new_shortcut::go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle two")?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    assert_eq!(editor_text(&app), "needle two");
    assert!(present(&app, "id:note-search-overlay")?);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "needle two");
    Ok(())
}
