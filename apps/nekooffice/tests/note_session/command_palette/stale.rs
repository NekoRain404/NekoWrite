use super::*;

#[test]
fn double_enter_executes_new_markdown_once() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.type_text(INPUT, "new")?;
    app.press_key("enter")?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.wait_for("id:note-tab-2")?;
    assert!(present(&app, "id:note-tab-1")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-tab-3")?);
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD •");
    Ok(())
}

#[test]
fn sequence_exhausted_uses_existing_failure_feedback_and_palette_can_reopen() -> Result<(), String>
{
    let mut app = start_with_note_seed(u64::MAX, u64::MAX)?;
    app.wait_for("id:page-home")?;
    open_palette(&mut app)?;
    app.press_key("enter")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    wait_text(
        &mut app,
        "id:bootstrap-status",
        crate::new_shortcut::NEW_FAILED,
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    open_palette(&mut app)?;
    assert!(present(&app, NEW_MD)?);
    app.press_key("escape")?;
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn filtering_repairs_selection_by_stable_id_not_row_index() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    app.press_key("down")?;
    app.press_key("down")?;
    assert!(selected_is(&app, CLOSE_TAB)?);
    app.type_text(INPUT, "new")?;
    assert!(selected_is(&app, NEW_MD)?);
    assert!(!present(&app, CLOSE_TAB)?);
    app.clear(INPUT)?;
    app.type_text(INPUT, "save")?;
    assert!(selected_is(&app, SAVE)?);
    app.press_key("enter")?;
    // The headless save dialog has no selected path; the existing cancel
    // feedback still proves the stable Save id, not a neighbouring row, ran.
    app.wait_for_gone(PALETTE, Duration::from_secs(2))?;
    app.wait_for("id:note-save-error")?;
    assert_eq!(
        view_text(&app, "id:note-save-error"),
        crate::save_new::DIALOG_FAILED
    );
    Ok(())
}
