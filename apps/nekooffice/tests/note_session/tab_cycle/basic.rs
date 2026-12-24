use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;

#[test]
fn headless_cycle_wraps_on_documents_home_templates_and_empty() -> Result<(), String> {
    let mut empty = start_headless()?;
    empty.wait_for("id:page-home")?;
    cycle_next(&mut empty)?;
    cycle_prev(&mut empty)?;
    assert!(present(&empty, "id:page-home")?);
    assert!(!present(&empty, "id:note-tab-1")?);
    assert!(!present(&empty, "id:note-editor")?);
    assert!(!present(&empty, "id:note-open-error")?);
    assert!(!present(&empty, "id:note-open-status")?);
    go_templates(&mut empty)?;
    cycle_next(&mut empty)?;
    cycle_prev(&mut empty)?;
    assert!(present(&empty, "id:page-templates")?);
    assert!(!present(&empty, "id:note-tab-1")?);

    let mut app = start_headless()?;
    three_named_tabs(&mut app)?;
    wait_title(&mut app, "three.md")?;
    let layout_selectors = [
        "id:note-tabs",
        "id:note-editor",
        "id:note-memory-source",
        "id:note-save",
    ];
    let before_bounds: Vec<_> = layout_selectors
        .iter()
        .map(|selector| bounds_snapshot(&app, selector))
        .collect::<Result<_, _>>()?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "one.md")?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "two.mdx")?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "three.md")?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "two.mdx")?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "one.md")?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "three.md")?;

    go_home(&mut app)?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "one.md")?;
    go_home(&mut app)?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "three.md")?;
    go_templates(&mut app)?;
    cycle_next(&mut app)?;
    wait_title(&mut app, "one.md")?;
    assert!(!present(&app, "id:page-templates")?);
    go_templates(&mut app)?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "three.md")?;
    assert!(!present(&app, "id:page-templates")?);
    for (index, selector) in layout_selectors.iter().enumerate() {
        assert_visible_layout(&app, selector)?;
        assert_eq!(
            bounds_snapshot(&app, selector)?,
            before_bounds[index],
            "cycling must not move {selector}"
        );
    }
    Ok(())
}

#[test]
fn body_undo_dirty_and_zero_ports_survive_round_trip() -> Result<(), String> {
    let (mut app, fake) = crate::save_new::fake_app(Vec::new())?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "one!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    go_home(&mut app)?;
    new_note(&mut app, true)?;
    paste(&mut app, "two")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");

    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "one!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(app.screen().enabled("id:note-undo")?);
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);

    cycle_next(&mut app)?;
    wait_title(&mut app, "Untitled MDX")?;
    assert_eq!(editor_text(&app), "two");
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    Ok(())
}

#[test]
fn single_tab_cycle_is_noop_and_preserves_save_result_and_dirty_body() -> Result<(), String> {
    let (mut app, _fake) = crate::save_new::fake_app(vec![crate::save_copy::PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    crate::save_new::save_path(&mut app, crate::save_copy::VALID_PATH)?;
    app.press("id:note-save")?;
    crate::save_new::wait_save_error(&mut app, crate::save_new::TARGET_EXISTS)?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    cycle_next(&mut app)?;
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::TARGET_EXISTS
    );
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn plain_tab_and_shift_tab_keep_gtk_focus_traversal_and_body() -> Result<(), String> {
    let mut forward = start_headless()?;
    forward.wait_for("id:page-home")?;
    forward.press_key("tab")?;
    forward.press_key("tab")?;
    forward.press_key("enter")?;
    forward.wait_for("id:page-templates")?;
    assert!(!present(&forward, "id:note-tab-1")?);
    assert!(present(&forward, "id:page-templates")?);

    let mut backward = start_headless()?;
    backward.wait_for("id:page-home")?;
    backward.press_key("shift+tab")?;
    backward.press_key("enter")?;
    backward.wait_for("id:data-location-panel")?;
    assert!(present(&backward, "id:data-location-panel")?);
    assert!(!present(&backward, "id:note-tab-1")?);

    // With an active document body, plain Tab/Shift+Tab never change the
    // active tab or body text.
    let mut app = start_headless()?;
    three_named_tabs(&mut app)?;
    go_home(&mut app)?;
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:page-templates")?;
    assert_eq!(view_text(&app, "id:note-tab-3"), "#3 three.md");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 one.md");
    go_home(&mut app)?;
    app.press("id:note-tab-3")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "three body");
    assert!(!present(&app, "id:note-tab-4")?);
    Ok(())
}

#[test]
fn opened_disk_tab_state_survives_cycling_with_a_memory_tab() -> Result<(), String> {
    use crate::open_disk::{
        CLEAN_BOUND, DISK_NOTICE, ReadStep, fixture_snapshot, start_disk_app, unique_dir,
    };
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "disk-cycle.md", b"disk body");
    let parts = start_disk_app(
        vec![ReadStep::Immediate(
            nekooffice_platform::SelectedFileReadOutcome::Read(snapshot),
        )],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    new_note(&mut app, false)?; // #1 memory
    go_home(&mut app)?;
    app.on_pick_paths(vec![std::path::PathBuf::from(path)])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-open-disk-notice"), DISK_NOTICE);
    assert_eq!(editor_text(&app), "disk body");
    cycle_prev(&mut app)?;
    wait_title(&mut app, "Untitled MD")?;
    assert!(!present(&app, "id:note-open-disk-notice")?);
    assert_eq!(editor_text(&app), "");
    cycle_next(&mut app)?;
    wait_title(&mut app, "disk-cycle.md")?;
    assert_eq!(view_text(&app, "id:note-open-disk-notice"), DISK_NOTICE);
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    assert_eq!(editor_text(&app), "disk body");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 disk-cycle.md");
    Ok(())
}

#[test]
fn editor_focused_plain_tab_and_shift_tab_move_focus_without_touching_body() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?; // #1
    paste(&mut app, "body")?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");

    // The editor has focus; plain Tab moves focus away (typing `x` no longer
    // edits the document) and leaves active/body/revision unchanged.
    app.press_key("tab")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");

    // Shift+Tab returns focus to the editor; typing `y` now edits the body,
    // proving the focus endpoint moved and came back without any cycle.
    app.press_key("shift+tab")?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    app.press_key("y")?;
    assert_eq!(editor_text(&app), "bodyy");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}
