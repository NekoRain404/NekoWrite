use super::support::*;
use super::*;
use nsh_core::picker::{Pick, PickedFile};

#[test]
fn home_latex_open_button_requests_one_bounded_tex_file_and_cancels_cleanly() -> Result<(), String>
{
    let mut app = start_english()?;
    assert_eq!(
        text(&app, "id:note-home-open-latex"),
        "Open LaTeX file (memory only)…"
    );
    begin_open_latex(&mut app)?;
    app.wait_for("id:note-open-pending")?;
    assert_eq!(
        text(&app, "id:note-open-pending"),
        "Waiting for a file selection…"
    );
    for selector in [
        "id:note-home-open-latex",
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-new-latex",
        "id:note-home-open-file",
    ] {
        assert!(!enabled(&app, selector)?, "{selector} must be disabled");
    }
    match app.pending_pick() {
        Some(Pick::Files(request)) => {
            assert_eq!(request.limit, 1);
            assert!(!request.multiple());
            assert!(!request.folder);
            assert_eq!(request.max_size, Some(8_388_608));
            assert_eq!(request.size_limit(), 8_388_608);
            assert_eq!(request.filters.len(), 1);
            assert_eq!(request.filters[0].name, "LaTeX");
            assert_eq!(request.filters[0].extensions, vec!["tex"]);
        }
        other => return Err(format!("expected one file pick request, got {other:?}")),
    }
    assert_eq!(app.picks().len(), 1);
    let _ = app.press("id:note-home-open-latex");
    assert_eq!(
        app.picks().len(),
        1,
        "repeat click must not start another picker"
    );
    assert!(app.pending_pick().is_some());

    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(enabled(&app, "id:note-home-open-latex")?);

    begin_open_latex(&mut app)?;
    assert!(!present(&app, "id:note-open-status")?);
    assert!(app.pending_pick().is_some());
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    Ok(())
}

#[test]
fn open_tex_creates_clean_named_memory_copy_with_no_save_controls() -> Result<(), String> {
    let mut app = start_english()?;
    begin_open_latex(&mut app)?;
    let raw = "\u{feff}\\unknown{文}\r\nline\rlast\nno-final".as_bytes();
    app.answer_pick(vec![picked_tex("dir/chapter.tex", raw)])?;
    app.wait_for("id:tex-editor")?;

    assert_eq!(text(&app, "id:note-tab-1"), "#1 chapter.tex");
    assert_eq!(text(&app, "id:note-tab-close-1"), "Close #1 chapter.tex");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(editor(&app), "\\unknown{文}\nline\nlast\nno-final");
    assert!(present(&app, "id:tex-document-panel")?);
    for selector in [
        "id:note-document-panel",
        "id:note-save",
        "id:note-save-copy",
        "id:note-rename",
        "id:note-history",
        "id:note-search-overlay",
        "id:command-palette",
    ] {
        assert!(!present(&app, selector)?, "{selector}");
    }
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-open-error")?);

    paste(&mut app, "X")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 chapter.tex •");
    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "\\unknown{文}\nline\nlast\nno-final");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    app.press("id:tex-redo")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "Close #1 chapter.tex? Unsaved changes will be lost when this tab closes."
    );
    assert!(!present(&app, "id:note-close-save")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn duplicate_picks_create_independent_memory_tabs() -> Result<(), String> {
    let mut app = start_english()?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("same.tex", b"first")])?;
    app.wait_for("id:tex-editor")?;
    go_home(&mut app)?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("same.tex", b"second")])?;
    app.wait_for("id:tex-editor")?;

    assert_eq!(text(&app, "id:note-tab-1"), "#1 same.tex");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 same.tex");
    assert_eq!(editor(&app), "second");

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "first");
    paste(&mut app, "X")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 same.tex •");
    app.press("id:note-tab-2")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "second");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 same.tex");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "first");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    app.press("id:note-tab-2")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor(&app), "second");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    Ok(())
}

#[test]
fn errors_do_not_create_tabs_and_reopen_clears_feedback() -> Result<(), String> {
    let mut app = start_english()?;
    let cases: Vec<(PickedFile, &str, &str)> = vec![
        (
            picked_tex("notes.md", b"x"),
            "The selected file is not a .tex file; no tab was opened.",
            "id:note-open-error",
        ),
        (
            PickedFile::too_large("big.tex", "text/x-tex", 8_388_609),
            "The selected file exceeds the memory-only open limit; no tab was opened.",
            "id:note-open-error",
        ),
        (
            picked_tex("bad.tex", b"\xFF\xFE"),
            "The selected file is not plain UTF-8 text without NUL characters; no tab was opened.",
            "id:note-open-error",
        ),
        (
            picked_tex("nul.tex", b"a\0b"),
            "The selected file is not plain UTF-8 text without NUL characters; no tab was opened.",
            "id:note-open-error",
        ),
    ];
    for (file, expected, selector) in cases {
        begin_open_latex(&mut app)?;
        app.answer_pick(vec![file])?;
        wait_text(&mut app, selector, expected)?;
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(!present(&app, "id:note-open-pending")?);
        assert!(!present(&app, "id:note-open-status")?);
    }
    begin_open_latex(&mut app)?;
    assert!(!present(&app, "id:note-open-error")?);
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    Ok(())
}

#[test]
fn chinese_copy_errors_and_literal_tex_filename() -> Result<(), String> {
    let mut app = start_chinese()?;
    wait_text(
        &mut app,
        "id:note-home-open-latex",
        "打开 LaTeX 文件（仅内存）…",
    )?;
    begin_open_latex(&mut app)?;
    wait_text(&mut app, "id:note-open-pending", "等待选择文件…")?;
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "未选择文件；未添加标签页。",
    )?;

    for (file, expected) in [
        (
            picked_tex("bad.md", b"x"),
            "所选文件不是 .tex 文件；未打开标签页。",
        ),
        (
            picked_tex("bad.tex", b"\xFF"),
            "所选文件不是不含 NUL 字符的纯 UTF-8 文本；未打开标签页。",
        ),
        (
            PickedFile::too_large("big.tex", "text/x-tex", 8_388_609),
            "所选文件超出仅内存打开限制；未打开标签页。",
        ),
    ] {
        begin_open_latex(&mut app)?;
        app.answer_pick(vec![file])?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-tab-1")?);
    }

    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("Untitled LaTeX.tex", b"body")])?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX.tex");
    assert_eq!(
        text(&app, "id:note-tab-close-1"),
        "关闭 #1 Untitled LaTeX.tex"
    );
    assert_eq!(text(&app, "id:tex-source-badge"), "LaTeX 源码 — 仅内存");
    paste(&mut app, "X")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "关闭 #1 Untitled LaTeX.tex？此标签页关闭后未保存的更改将丢失。"
    );
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn ticket_and_sequence_exhaustion_show_the_same_localized_error() -> Result<(), String> {
    let mut ticket = start_english_ticket(u64::MAX)?;
    ticket.wait_for("id:page-home")?;
    let _ = ticket.press("id:note-home-open-latex");
    assert!(ticket.pending_pick().is_none());
    assert!(ticket.picks().is_empty());
    wait_text(
        &mut ticket,
        "id:note-open-error",
        "The in-memory open sequence is exhausted; no tab was opened.",
    )?;
    assert!(!present(&ticket, "id:note-tab-1")?);

    let mut sequence = start_english_sequence(u64::MAX, 0)?;
    sequence.wait_for("id:page-home")?;
    begin_open_latex(&mut sequence)?;
    sequence.answer_pick(vec![picked_tex("x.tex", b"x")])?;
    wait_text(
        &mut sequence,
        "id:note-open-error",
        "The in-memory open sequence is exhausted; no tab was opened.",
    )?;
    assert!(!present(&sequence, "id:note-tab-1")?);
    assert!(!present(&sequence, "id:note-open-pending")?);
    Ok(())
}
