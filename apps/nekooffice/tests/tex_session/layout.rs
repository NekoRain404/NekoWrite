use super::overwrite_support::*;
use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use std::path::PathBuf;

const TOOLBAR: [&str; 6] = [
    "id:tex-source-badge",
    "id:tex-dirty-status",
    "id:tex-undo",
    "id:tex-redo",
    "id:tex-save",
    "id:tex-save-copy",
];

fn assert_inside(
    app: &Headless,
    selector: &str,
    width: f32,
    height: f32,
) -> Result<(f32, f32, f32, f32), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible and unclipped: {layout:?}"
    );
    let bounds = layout.bounds;
    let left = bounds.origin.x.0;
    let top = bounds.origin.y.0;
    let right = left + bounds.size.width.0;
    let bottom = top + bounds.size.height.0;
    assert!(
        bounds.size.width.0 > 0.0 && bounds.size.height.0 > 0.0,
        "{selector} must have nonzero bounds: {bounds:?}"
    );
    assert!(
        left >= -0.5 && top >= -0.5 && right <= width + 0.5 && bottom <= height + 0.5,
        "{selector} must stay inside {width}x{height}: {bounds:?}"
    );
    Ok((left, top, bounds.size.width.0, bounds.size.height.0))
}

fn assert_reading_order(app: &Headless, selectors: &[&str]) -> Result<(), String> {
    let mut positions = Vec::new();
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("{selector} has no layout"))?;
        let b = layout.bounds;
        positions.push((
            selector,
            b.origin.x.0,
            b.origin.y.0,
            b.size.width.0,
            b.size.height.0,
        ));
    }
    for pair in positions.windows(2) {
        let (first, fx, fy, fw, fh) = pair[0];
        let (second, sx, sy, _sw, _sh) = pair[1];
        let overlaps_vertically = (fy + fh).min(sy + _sh) - fy.max(sy) > 0.5;
        if overlaps_vertically {
            assert!(
                fx + fw <= sx + 0.5,
                "visual reading order changed on one row: {first} at ({fx}, {fy}, {fw}) before {second} at ({sx}, {sy})"
            );
        } else {
            assert!(
                sy >= fy + fh - 0.5,
                "wrapped reading order changed: {first} at ({fx}, {fy}, {fh}) before {second} at ({sx}, {sy})"
            );
        }
    }
    Ok(())
}

fn assert_locale_fits(locale: &str, width: f32) -> Result<(), String> {
    let mut app = if locale == "ja" {
        start_japanese_sized(width, 640.0)?
    } else {
        start_chinese_sized(width, 640.0)?
    };
    let new_label = if locale == "ja" {
        "新しい LaTeX 文書"
    } else {
        "新建 LaTeX 文档"
    };
    wait_text(&mut app, "id:note-home-new-latex", new_label)?;
    if width >= 960.0 {
        assert_inside(&app, "id:note-home-open-latex", width, 640.0)
            .map_err(|error| format!("{locale} home open {error}"))?;
    }
    new_tex(&mut app)?;

    for (phase, dirty) in [("clean", false), ("dirty", true)] {
        if dirty {
            paste(&mut app, "内容")?;
        }
        for selector in TOOLBAR {
            assert_inside(&app, selector, width, 640.0)
                .map_err(|error| format!("{locale} {phase} {error}"))?;
        }
        assert_inside(&app, "id:tex-editor", width, 640.0)
            .map_err(|error| format!("{locale} {phase} {error}"))?;
        assert_reading_order(&app, &TOOLBAR)
            .map_err(|error| format!("{locale} {phase} {error}"))?;
    }
    assert!(enabled(&app, "id:tex-undo")?);
    assert!(!enabled(&app, "id:tex-redo")?);
    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "");
    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), "内容");
    paste(&mut app, "bad\0text")?;
    let edit_error = if locale == "ja" {
        "編集が拒否されたため、ソースを最後に受け付けられたメモリ内テキストに戻しました。"
    } else {
        "编辑被拒绝；源码已恢复为上次接受的内存文本。"
    };
    wait_text(&mut app, "id:tex-edit-error", edit_error)?;
    assert_inside(&app, "id:tex-edit-error", width, 640.0)
        .map_err(|error| format!("{locale} error {error}"))?;
    assert_eq!(editor(&app), "内容");
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        if locale == "ja" {
            "未保存の変更があります — メモリ内のみで、保存されていません"
        } else {
            "未保存的更改——仅在内存中，未保存到文件"
        }
    );
    assert_inside(&app, "id:tex-editor", width, 640.0)
        .map_err(|error| format!("{locale} error editor {error}"))?;
    Ok(())
}

#[test]
fn localized_tex_toolbar_fits_at_420_clean_and_dirty() -> Result<(), String> {
    for locale in ["ja", "zh-CN"] {
        assert_locale_fits(locale, 420.0)?;
    }
    Ok(())
}

#[test]
fn localized_tex_toolbar_keeps_order_and_fits_at_960() -> Result<(), String> {
    for locale in ["ja", "zh-CN"] {
        assert_locale_fits(locale, 960.0)?;
    }
    Ok(())
}

fn assert_feedback_fits(app: &Headless, selector: &str) -> Result<(), String> {
    assert_inside(app, selector, 420.0, 640.0)?;
    Ok(())
}

#[test]
fn saved_bound_status_and_long_reason_fit_at_420() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_japanese_sized_with_save_port(420.0, 640.0, Arc::new(fake.clone()))?;
    wait_text(&mut app, "id:note-home-new-latex", "新しい LaTeX 文書")?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/layout-save.tex")))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "選択したファイルに保存しました。",
    )?;
    for selector in [
        "id:tex-save",
        "id:tex-save-status",
        "id:tex-save-reason",
        "id:tex-dirty-status",
        "id:tex-undo",
        "id:tex-redo",
    ] {
        assert_feedback_fits(&app, selector).map_err(|error| format!("ja bound {error}"))?;
    }
    assert_eq!(
        text(&app, "id:tex-save-reason"),
        "未保存の変更はありません。"
    );
    assert!(!present(&app, "id:tex-source-badge")?);
    paste(&mut app, "追加")?;
    assert!(!present(&app, "id:tex-save-reason")?);
    assert!(enabled(&app, "id:tex-save")?);
    for selector in ["id:tex-save", "id:tex-dirty-status"] {
        assert_feedback_fits(&app, selector).map_err(|error| format!("ja bound dirty {error}"))?;
    }
    Ok(())
}

#[test]
fn unknown_error_and_blocked_reason_fit_at_420_in_chinese() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(not_created(
        SelectedFileWriteOutcome::Unconfirmed,
    ))]);
    let mut app = start_chinese_sized_with_save_port(420.0, 640.0, Arc::new(fake))?;
    wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
    new_tex(&mut app)?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/layout-unknown.tex")))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-error",
        "无法确认保存结果；所选文件可能已创建，也可能没有。由于结果未知，保存和关闭已被阻止。",
    )?;
    assert_feedback_fits(&app, "id:tex-save-error")
        .map_err(|error| format!("zh unknown {error}"))?;
    assert_feedback_fits(&app, "id:tex-save").map_err(|error| format!("zh save {error}"))?;
    assert!(!present(&app, "id:tex-save-reason")?);
    Ok(())
}

#[test]
fn chinese_960_bound_clean_dirty_and_long_errors_fit() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let check = ScriptedCheckPort::new(vec![
        CheckStep::Immediate(nekooffice_platform::ExistingFileCheckOutcome::Changed),
        CheckStep::Immediate(nekooffice_platform::ExistingFileCheckOutcome::MatchesBaseline),
    ]);
    let replace = ScriptedReplacePort::new(vec![ReplaceStep::Immediate(
        nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome::Unknown,
    )]);
    let mut app = start_chinese_sized_with_ports(
        960.0,
        640.0,
        Arc::new(fake),
        Arc::new(check),
        Arc::new(replace),
    )?;
    wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
    new_tex(&mut app)?;
    paste(&mut app, "正文")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/layout-zh.tex")))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", "已保存到所选文件。")?;
    assert_eq!(text(&app, "id:tex-save-reason"), "没有未保存的更改。");
    for selector in ["id:tex-save", "id:tex-save-reason", "id:tex-dirty-status"] {
        assert_inside(&app, selector, 960.0, 640.0)
            .map_err(|error| format!("zh 960 clean {error}"))?;
    }

    paste(&mut app, "更改")?;
    assert!(!present(&app, "id:tex-save-reason")?);
    assert!(enabled(&app, "id:tex-save")?);
    for selector in ["id:tex-save", "id:tex-dirty-status"] {
        assert_inside(&app, selector, 960.0, 640.0)
            .map_err(|error| format!("zh 960 dirty {error}"))?;
    }
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-error",
        "文件自上次保存后已在磁盘上发生变化；未覆盖任何内容。你的编辑仍未保存。",
    )?;
    for selector in ["id:tex-save", "id:tex-save-error", "id:tex-dirty-status"] {
        assert_inside(&app, selector, 960.0, 640.0)
            .map_err(|error| format!("zh 960 changed {error}"))?;
    }

    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-error",
        "无法确认保存结果；文件可能已被替换，也可能没有。由于结果未知，保存和关闭已被阻止。",
    )?;
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "保存结果未确认——保存和关闭已阻止。"
    );
    for selector in ["id:tex-save", "id:tex-save-error", "id:tex-dirty-status"] {
        assert_inside(&app, selector, 960.0, 640.0)
            .map_err(|error| format!("zh 960 unknown {error}"))?;
    }
    Ok(())
}

#[test]
fn copy_status_and_unknown_error_fit_at_420_and_960() -> Result<(), String> {
    const SAVED: &str = "この操作を開始した時点のソースのコピーを、選択した新しいファイルに保存しました。このタブと保存状態は変更されていません。";
    const UNKNOWN: &str = "コピーの結果を確認できません。選択したファイルが存在するかどうかは不明です。再試行する前にパスを確認してください。このタブは変更されていません。";
    for width in [420.0, 960.0] {
        let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
        let mut app = start_japanese_sized_with_save_port(width, 640.0, Arc::new(fake))?;
        wait_text(&mut app, "id:note-home-new-latex", "新しい LaTeX 文書")?;
        new_tex(&mut app)?;
        app.on_pick_save_path(Some(PathBuf::from("/tmp/layout-copy.tex")))?;
        app.press("id:tex-save-copy")?;
        wait_text(&mut app, "id:tex-save-copy-status", SAVED)?;
        for selector in [
            "id:tex-save",
            "id:tex-save-copy",
            "id:tex-save-copy-status",
            "id:tex-dirty-status",
            "id:tex-editor",
        ] {
            assert_inside(&app, selector, width, 640.0)
                .map_err(|error| format!("ja copy {width} {error}"))?;
        }
    }

    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(not_created(
        SelectedFileWriteOutcome::Unconfirmed,
    ))]);
    let mut app = start_japanese_sized_with_save_port(420.0, 640.0, Arc::new(fake))?;
    wait_text(&mut app, "id:note-home-new-latex", "新しい LaTeX 文書")?;
    new_tex(&mut app)?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/layout-copy-unknown.tex")))?;
    app.press("id:tex-save-copy")?;
    wait_text(&mut app, "id:tex-save-copy-error", UNKNOWN)?;
    for selector in [
        "id:tex-save-copy",
        "id:tex-save-copy-error",
        "id:tex-dirty-status",
    ] {
        assert_inside(&app, selector, 420.0, 640.0)
            .map_err(|error| format!("ja copy unknown {error}"))?;
    }
    assert!(!present(&app, "id:tex-save-copy-status")?);
    Ok(())
}
