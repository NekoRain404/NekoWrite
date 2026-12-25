use super::support::*;

#[test]
fn home_creates_memory_only_tex_tab_and_edits_with_model_undo() -> Result<(), String> {
    let mut app = start_english()?;
    assert!(present(&app, "id:note-home-new-latex")?);
    new_tex(&mut app)?;

    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(editor(&app), "");
    assert!(present(&app, "id:tex-document-panel")?);
    assert!(!present(&app, "id:note-document-panel")?);
    assert!(!present(&app, "id:note-editor")?);
    assert!(!present(&app, "id:note-save")?);
    assert!(!present(&app, "id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    assert!(!present(&app, "id:note-history")?);
    assert!(!enabled(&app, "id:tex-undo")?);
    assert!(!enabled(&app, "id:tex-redo")?);
    assert_eq!(text(&app, "id:tex-undo"), "Undo LaTeX edit");
    assert_eq!(text(&app, "id:tex-redo"), "Redo LaTeX edit");

    let body = "\\documentclass{article}\n\\unknowncommand{文}\n";
    paste(&mut app, body)?;
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(enabled(&app, "id:tex-undo")?);

    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(!enabled(&app, "id:tex-undo")?);
    assert!(enabled(&app, "id:tex-redo")?);

    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    Ok(())
}

#[test]
fn chinese_locale_rerenders_tex_title_badge_and_accessible_editor_label() -> Result<(), String> {
    let mut app = start_chinese()?;
    wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
    new_tex(&mut app)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 未命名 LaTeX");
    assert_eq!(text(&app, "id:note-tab-close-1"), "关闭 #1 未命名 LaTeX");
    assert_eq!(text(&app, "id:tex-source-badge"), "LaTeX 源码 — 仅内存");
    assert_eq!(text(&app, "id:tex-undo"), "撤销 LaTeX 编辑");
    assert_eq!(text(&app, "id:tex-editor"), "LaTeX 源码");
    Ok(())
}

#[test]
fn refused_tex_callback_restores_text_and_shows_existing_edit_error() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "accepted")?;
    paste(&mut app, "bad\0text")?;
    assert_eq!(
        text(&app, "id:tex-edit-error"),
        "Edit rejected; the source was restored to the last accepted memory text."
    );
    assert_eq!(editor(&app), "accepted");
    paste(&mut app, "accepted again")?;
    assert!(!present(&app, "id:tex-edit-error")?);
    assert_eq!(editor(&app), "acceptedaccepted again");
    Ok(())
}
