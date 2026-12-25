use super::support::*;
use super::*;

#[test]
fn navigation_and_tab_switch_silently_drop_late_tex_picker_results() -> Result<(), String> {
    let mut app = start_english()?;
    begin_open_latex(&mut app)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_tex("late.tex", b"late")])?;
    assert!(present(&app, "id:page-templates")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    go_home(&mut app)?;

    new_tex(&mut app)?;
    paste(&mut app, "keep")?;
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_tex("late.tex", b"late")])?;
    assert_eq!(editor(&app), "keep");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn close_prompt_invalidates_pending_tex_picker_and_blocks_new_picks() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_tex("late.tex", b"late")])?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);

    assert!(!enabled(&app, "id:note-home-open-latex")?);
    let _ = app.press("id:note-home-open-latex");
    assert!(app.pending_pick().is_none());
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "draft");
    Ok(())
}

#[test]
fn dirty_existing_tex_tab_survives_late_picker_and_error() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "keep-me")?;
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("bad.md", b"x")])?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The selected file is not a .tex file; no tab was opened.",
    )?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "keep-me");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn panel_open_while_tex_pick_pending_invalidates_silently() -> Result<(), String> {
    let mut app = start_english()?;
    begin_open_latex(&mut app)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:note-open-pending")?);
    app.answer_pick(vec![picked_tex("late.tex", b"late")])?;
    assert!(present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn stale_late_result_does_not_overwrite_a_newer_tex_pick_or_existing_tab() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "existing")?;
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:note-open-pending")?);
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    assert!(app.pending_pick().is_some());
    let picks_before = app.picks().len();

    // Answer the older still-pending request first: its stale ticket must not
    // clear or overwrite the newer current request.
    app.answer_pick(vec![picked_tex("old.tex", b"old")])?;
    assert_eq!(app.picks().len(), picks_before);
    assert!(present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");

    app.answer_pick(vec![picked_tex("new.tex", b"new")])?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 new.tex");
    assert_eq!(editor(&app), "new");
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "existing");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    Ok(())
}
