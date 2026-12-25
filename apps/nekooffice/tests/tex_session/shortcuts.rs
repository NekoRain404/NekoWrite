use super::overwrite_support::*;
use super::support::*;
use super::*;

#[test]
fn tex_context_blocks_note_shortcuts_and_palette_but_closes_and_cycles() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "text")?;

    app.press_key("mod+n")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(!present(&app, "id:note-tab-2")?);

    app.on_pick_save_path(None)?;
    app.press_key("mod+s")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "Save cancelled; no file was written.",
    )?;
    assert!(!present(&app, "id:note-save")?);
    assert!(!present(&app, "id:note-save-status")?);

    app.press_key("mod+k")?;
    assert!(!present(&app, "id:note-search-overlay")?);

    app.press_key("mod+shift+p")?;
    assert!(!present(&app, "id:command-palette")?);

    app.press_key("mod+w")?;
    app.wait_for("id:note-close-prompt")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor(&app), "text");

    go_home(&mut app)?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 Untitled LaTeX");
    app.press_key("mod+tab")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "text");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    Ok(())
}

#[test]
fn tex_undo_and_redo_shortcuts_move_exact_model_history_and_stay_dirty() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "first")?;
    assert_eq!(editor(&app), "first");
    app.press_key("mod+z")?;
    assert_eq!(editor(&app), "");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    app.press_key("mod+shift+z")?;
    assert_eq!(editor(&app), "first");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn bound_ctrl_s_overwrites_without_dialog_or_path_picker() -> Result<(), String> {
    let fixture = ReplaceFixture::new("shortcut-overwrite")?;
    let target = fixture.path("doc.tex");
    let baseline = fixture.baseline("next.tex")?;
    let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(
        nekooffice_platform::ExistingFileCheckOutcome::MatchesBaseline,
    )]);
    let replace = ScriptedReplacePort::new(vec![ReplaceStep::Immediate(
        nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome::Replaced {
            baseline,
        },
    )]);
    let mut app = start_english_with_ports(
        Arc::new(nekooffice_platform::LinuxSelectedFilePort::new()),
        Arc::new(check),
        Arc::new(replace.clone()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "first")?;
    app.on_pick_save_path(Some(target))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "Saved to the selected file.",
    )?;
    paste(&mut app, "second")?;
    let requests_before = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", "Saved to the file.")?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(replace.calls()[0].bytes, b"firstsecond");
    assert_eq!(text(&app, "id:tex-save"), "Save");
    Ok(())
}
