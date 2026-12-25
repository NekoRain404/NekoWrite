use super::support::*;
use super::*;

fn close_prompt_expects(
    app: &Headless,
    title: &str,
    discard: &str,
    cancel: &str,
) -> Result<(), String> {
    assert_eq!(text(app, "id:note-close-prompt"), title);
    assert_eq!(text(app, "id:note-close-prompt-title"), title);
    assert_eq!(text(app, "id:note-close-discard"), discard);
    assert_eq!(text(app, "id:note-close-cancel"), cancel);
    Ok(())
}

#[test]
fn live_locale_switch_updates_pending_and_untitled_but_not_literal_filename() -> Result<(), String>
{
    let tag = Arc::new(Mutex::new("ja".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable(tag.clone(), calls.clone())?;
    wait_text(
        &mut app,
        "id:note-home-open-latex",
        "LaTeX ファイルを開く（メモリのみ）…",
    )?;
    begin_open_latex(&mut app)?;
    wait_text(
        &mut app,
        "id:note-open-pending",
        "ファイルの選択を待っています…",
    )?;

    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-open-pending", "等待选择文件…")?;
    app.answer_pick(vec![picked_tex("Untitled LaTeX.tex", b"opened-body")])?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex");
    assert_eq!(text(&app, "id:tex-source-badge"), "LaTeX 源码 — 仅内存");
    assert_eq!(editor(&app), "opened-body");

    switch_locale(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:tex-source-badge", "LaTeX ソース — メモリのみ")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex");
    assert_eq!(editor(&app), "opened-body");

    go_home(&mut app)?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 無題の LaTeX");
    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-tab-2", "#2 未命名 LaTeX")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex");

    paste(&mut app, "untitled-edit")?;
    app.press("id:note-tab-close-2")?;
    app.wait_for("id:note-close-prompt")?;
    close_prompt_expects(
        &app,
        "关闭 #2 未命名 LaTeX？此标签页关闭后未保存的更改将丢失。",
        "放弃更改",
        "取消",
    )?;
    switch_locale(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "#2 無題の LaTeX を閉じますか？このタブを閉じると、未保存の変更は失われます。",
    )?;
    close_prompt_expects(
        &app,
        "#2 無題の LaTeX を閉じますか？このタブを閉じると、未保存の変更は失われます。",
        "変更を破棄",
        "キャンセル",
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 無題の LaTeX •");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex");

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    paste(&mut app, "opened-edit")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    close_prompt_expects(
        &app,
        "#1 Untitled LaTeX.tex を閉じますか？このタブを閉じると、未保存の変更は失われます。",
        "変更を破棄",
        "キャンセル",
    )?;
    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "关闭 #1 Untitled LaTeX.tex？此标签页关闭后未保存的更改将丢失。",
    )?;
    close_prompt_expects(
        &app,
        "关闭 #1 Untitled LaTeX.tex？此标签页关闭后未保存的更改将丢失。",
        "放弃更改",
        "取消",
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex •");
    Ok(())
}

#[test]
fn live_locale_switch_updates_tex_cancel_and_error_feedback() -> Result<(), String> {
    let tag = Arc::new(Mutex::new("ja".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable(tag.clone(), calls.clone())?;
    wait_text(
        &mut app,
        "id:note-home-open-latex",
        "LaTeX ファイルを開く（メモリのみ）…",
    )?;
    begin_open_latex(&mut app)?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "ファイルが選択されなかったため、タブは追加されませんでした。",
    )?;
    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "未选择文件；未添加标签页。",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);

    begin_open_latex(&mut app)?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked_tex("bad.md", b"x")])?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "所选文件不是 .tex 文件；未打开标签页。",
    )?;
    switch_locale(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "選択したファイルは .tex ファイルではないため、タブを開きませんでした。",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-latex")?);
    Ok(())
}
