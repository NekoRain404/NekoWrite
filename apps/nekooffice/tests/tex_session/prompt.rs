use super::support::*;
use super::*;

#[test]
fn chinese_tex_close_prompt_localizes_title_and_keeps_shared_selectors() -> Result<(), String> {
    let mut app = start_chinese()?;
    new_tex(&mut app)?;
    paste(&mut app, "内容")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "关闭 #1 未命名 LaTeX？此标签页关闭后未保存的更改将丢失。"
    );
    assert_eq!(text(&app, "id:note-close-cancel"), "取消");
    assert_eq!(text(&app, "id:note-close-discard"), "放弃更改");
    assert!(!present(&app, "id:note-close-save")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    assert!(!present(&app, "id:note-close-save-reason")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor(&app), "内容");
    Ok(())
}

#[test]
fn close_prompt_blocks_tex_edit_and_undo_until_cancelled() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "before")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press_key("mod+z")?;
    assert_eq!(editor(&app), "before");
    assert!(present(&app, "id:note-close-prompt")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press_key("mod+z")?;
    assert_eq!(editor(&app), "");
    Ok(())
}
