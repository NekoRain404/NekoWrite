use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use std::path::PathBuf;

const TOGGLE: &str = "id:tex-outline-toggle";
const PANEL: &str = "id:tex-outline-panel";

fn item(index: usize) -> String {
    format!("id:tex-outline-item-{index}")
}

fn open_outline(app: &mut Headless) -> Result<(), String> {
    app.press(TOGGLE)?;
    app.wait_for(PANEL)?;
    Ok(())
}

fn bounds(app: &Headless, selector: &str) -> Result<(f32, f32, f32, f32), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(!layout.hidden, "{selector} must be visible: {layout:?}");
    let b = layout.bounds;
    Ok((b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0))
}

fn assert_inside(app: &Headless, selector: &str, width: f32, height: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible and unclipped: {layout:?}"
    );
    let (x, y, w, h) = bounds(app, selector)?;
    assert!(w > 0.0 && h > 0.0, "{selector} must have nonzero bounds");
    assert!(
        x >= -0.5 && y >= -0.5 && x + w <= width + 0.5 && y + h <= height + 0.5,
        "{selector} must stay inside {width}x{height}: {x},{y} {w}x{h}"
    );
    Ok(())
}

fn labels(app: &Headless, count: usize) -> Vec<String> {
    (0..count).map(|index| text(app, &item(index))).collect()
}

fn visible_height(app: &Headless, selector: &str, height: f32) -> Result<f32, String> {
    let nodes = app.screen().layout_nodes();
    let test_id = selector
        .strip_prefix("id:")
        .ok_or_else(|| format!("not a test-id selector: {selector}"))?;
    let node = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .ok_or_else(|| format!("{selector} has no layout node"))?;
    let mut top = node.bounds.origin.y.0.max(0.0);
    let mut bottom = (node.bounds.origin.y.0 + node.bounds.size.height.0).min(height);
    let mut parent = node.parent;
    while let Some(clip) = nodes.iter().find(|candidate| candidate.id == parent) {
        if clip.clips || clip.scroll.is_some() {
            top = top.max(clip.bounds.origin.y.0);
            bottom = bottom.min(clip.bounds.origin.y.0 + clip.bounds.size.height.0);
        }
        parent = clip.parent;
    }
    Ok((bottom - top).max(0.0))
}

fn assert_editor_visible(app: &Headless, width: f32, height: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout("id:tex-editor")?
        .ok_or("tex-editor has no layout")?;
    assert!(!layout.hidden, "tex-editor hidden");
    let b = layout.bounds;
    let (x, w) = (b.origin.x.0, b.size.width.0);
    let visible = visible_height(app, "id:tex-editor", height)?;
    assert!(
        visible >= 60.0,
        "tex-editor visible height {visible} < 60 at {width}x{height}"
    );
    assert!(
        x >= -0.5 && x + w <= width + 0.5,
        "tex-editor horizontal overflow: {x}+{w} at {width}"
    );
    Ok(())
}

#[test]
fn outline_toggle_starts_collapsed_and_lists_commands_in_source_order() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    assert!(present(&app, TOGGLE)?);
    assert_eq!(text(&app, TOGGLE), "Outline");
    assert!(!present(&app, PANEL)?);

    let body = concat!(
        "\\part{P}\n",
        "\\section{One}\n",
        "% \\section{Hidden}\n",
        "\\subsection{Sub}\n",
        "\\input{chapters/a}\n",
        "\\includegraphics{x.png}\n",
        "\\include{app}"
    );
    paste(&mut app, body)?;
    open_outline(&mut app)?;
    assert_eq!(text(&app, PANEL), "Outline");
    let entries = labels(&app, 5);
    assert_eq!(
        entries,
        vec![
            "\\part{P}",
            "\\section{One}",
            "\\subsection{Sub}",
            "\\input{chapters/a}",
            "\\include{app}",
        ]
    );
    assert!(!present(&app, "id:tex-outline-empty")?);
    assert!(!present(&app, "id:tex-outline-truncated")?);
    app.press(TOGGLE)?;
    app.wait_for_gone(PANEL, Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn outline_empty_text_and_live_edit_delete_undo_redo_refresh() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    open_outline(&mut app)?;
    wait_text(
        &mut app,
        "id:tex-outline-empty",
        "No section or include commands found.",
    )?;
    assert!(!present(&app, &item(0))?);

    paste(&mut app, "\\section{A}\n")?;
    wait_text(&mut app, &item(0), "\\section{A}")?;
    assert!(!present(&app, "id:tex-outline-empty")?);
    paste(&mut app, "\\subsection{B}\n")?;
    wait_text(&mut app, &item(1), "\\subsection{B}")?;
    assert_eq!(labels(&app, 2), vec!["\\section{A}", "\\subsection{B}"]);

    app.press_key("mod+z")?;
    app.wait_for_gone(&item(1), Duration::from_secs(2))?;
    assert_eq!(text(&app, &item(0)), "\\section{A}");
    app.press_key("mod+shift+z")?;
    wait_text(&mut app, &item(1), "\\subsection{B}")?;
    app.press_key("mod+z")?;
    app.wait_for_gone(&item(1), Duration::from_secs(2))?;
    app.press_key("mod+z")?;
    wait_text(
        &mut app,
        "id:tex-outline-empty",
        "No section or include commands found.",
    )?;

    app.press_key("mod+shift+z")?;
    wait_text(&mut app, &item(0), "\\section{A}")?;
    app.press_key("mod+shift+z")?;
    wait_text(&mut app, &item(1), "\\subsection{B}")?;
    app.clear("id:tex-editor")?;
    assert_eq!(editor(&app), "");
    wait_text(
        &mut app,
        "id:tex-outline-empty",
        "No section or include commands found.",
    )?;
    assert!(!present(&app, &item(0))?);
    Ok(())
}

#[test]
fn outline_resets_on_note_and_multiple_tex_tab_switches_without_mixing() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "\\section{First}")?;
    open_outline(&mut app)?;
    wait_text(&mut app, &item(0), "\\section{First}")?;

    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, TOGGLE)?);
    assert!(!present(&app, PANEL)?);

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert!(!present(&app, PANEL)?);
    open_outline(&mut app)?;
    wait_text(&mut app, &item(0), "\\section{First}")?;

    go_home(&mut app)?;
    new_tex(&mut app)?;
    assert!(!present(&app, PANEL)?);
    paste(&mut app, "\\input{Second}")?;
    open_outline(&mut app)?;
    wait_text(&mut app, &item(0), "\\input{Second}")?;
    assert!(!present(&app, &item(1))?);

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert!(!present(&app, PANEL)?);
    open_outline(&mut app)?;
    wait_text(&mut app, &item(0), "\\section{First}")?;

    app.press("id:note-tab-3")?;
    app.wait_for("id:tex-editor")?;
    assert!(!present(&app, PANEL)?);
    open_outline(&mut app)?;
    wait_text(&mut app, &item(0), "\\input{Second}")?;
    assert!(!present(&app, &item(1))?);
    Ok(())
}

#[test]
fn outline_prompt_and_close_reset_and_new_tex_starts_collapsed() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "\\section{Dirty}")?;
    open_outline(&mut app)?;
    assert!(enabled(&app, &item(0))?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!enabled(&app, &item(0))?);
    assert!(present(&app, PANEL)?);
    assert!(app.press(&item(0)).is_err(), "disabled item must not press");
    assert_eq!(editor(&app), "\\section{Dirty}");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert!(enabled(&app, &item(0))?);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, PANEL)?);
    new_tex(&mut app)?;
    assert!(!present(&app, PANEL)?);
    assert!(present(&app, TOGGLE)?);
    Ok(())
}

#[test]
fn outline_items_disable_during_ime_composition_and_recover() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "\\section{Compose}")?;
    open_outline(&mut app)?;
    assert!(enabled(&app, &item(0))?);
    let before = editor(&app);

    app.compose("id:tex-editor", "ni")?;
    assert!(!enabled(&app, &item(0))?);
    assert!(app.press(&item(0)).is_err());
    assert_eq!(editor(&app), before);
    assert_eq!(text(&app, &item(0)), "\\section{Compose}");

    app.compose("id:tex-editor", "")?;
    assert!(enabled(&app, &item(0))?);
    assert_eq!(text(&app, &item(0)), "\\section{Compose}");
    Ok(())
}

#[test]
fn outline_jump_moves_exact_utf16_caret_without_editing_or_undo_entry() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_save_port(Arc::new(fake))?;
    new_tex(&mut app)?;
    let body = "😀\\section{A}\n\\subsection{B}\n\\input{chapters/missing}\n";
    paste(&mut app, body)?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-outline.tex")))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "Saved to the selected file.",
    )?;
    open_outline(&mut app)?;

    assert_eq!(text(&app, &item(0)), "\\section{A}");
    assert_eq!(text(&app, &item(1)), "\\subsection{B}");
    assert_eq!(text(&app, &item(2)), "\\input{chapters/missing}");

    app.press(&item(2))?;
    app.press(&item(1))?;
    assert!(present(&app, PANEL)?, "panel stays open after jumps");
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert_eq!(
        text(&app, "id:tex-save-status"),
        "Saved to the selected file."
    );
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");
    assert!(enabled(&app, "id:tex-undo")?);
    assert!(!enabled(&app, "id:tex-redo")?);

    // The editor is focused at the UTF-16 caret of item 1 (after the emoji and
    // first section); pasting a marker inserts exactly there.
    paste(&mut app, "|")?;
    let expected = "😀\\section{A}\n|\\subsection{B}\n\\input{chapters/missing}\n";
    assert_eq!(editor(&app), expected);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);

    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), body, "jump added no undo entry");
    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), expected);
    Ok(())
}

#[test]
fn outline_click_on_first_emoji_offsets_and_undo_stack_before_save() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    let body = "😀\\section{A}\n\\input{b}";
    paste(&mut app, body)?;
    open_outline(&mut app)?;
    assert!(enabled(&app, "id:tex-undo")?);
    app.press(&item(0))?;
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(enabled(&app, "id:tex-undo")?);
    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "", "no extra edit from jump");
    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), body);
    app.press(&item(0))?;
    paste(&mut app, "|")?;
    assert_eq!(editor(&app), "😀|\\section{A}\n\\input{b}");
    Ok(())
}

#[test]
fn outline_stays_unchanged_across_save_success_failure_and_unknown() -> Result<(), String> {
    let body = "\\section{Stable}\n\\input{chapters/a}";
    let outcomes = [
        (created(), None, Some("Saved to the selected file.")),
        (
            not_created(SelectedFileWriteOutcome::Failed),
            Some("The file could not be saved; no file was written."),
            None,
        ),
        (
            not_created(SelectedFileWriteOutcome::Unconfirmed),
            Some(
                "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.",
            ),
            None,
        ),
    ];
    for (creation, error, status) in outcomes {
        let fake = ScriptedSavePort::new(vec![PortStep::Immediate(creation)]);
        let mut app = start_english_with_save_port(Arc::new(fake))?;
        new_tex(&mut app)?;
        paste(&mut app, body)?;
        open_outline(&mut app)?;
        assert_eq!(
            labels(&app, 2),
            vec!["\\section{Stable}", "\\input{chapters/a}"]
        );
        app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-outline-save.tex")))?;
        app.press("id:tex-save")?;
        if let Some(error) = error {
            wait_text(&mut app, "id:tex-save-error", error)?;
        }
        if let Some(status) = status {
            wait_text(&mut app, "id:tex-save-status", status)?;
        }
        assert!(present(&app, PANEL)?);
        assert_eq!(
            labels(&app, 2),
            vec!["\\section{Stable}", "\\input{chapters/a}"]
        );
    }
    Ok(())
}

#[test]
fn outline_copy_is_localized_in_english_and_chinese_and_truncates_at_512() -> Result<(), String> {
    let cases = [
        (
            "en",
            "Outline",
            "No section or include commands found.",
            "More structure entries were omitted.",
        ),
        (
            "zh-CN",
            "大纲",
            "未找到章节或包含命令。",
            "已省略更多结构条目。",
        ),
    ];
    for (locale, toggle, empty, truncated) in cases {
        let mut app = if locale == "en" {
            start_english()?
        } else {
            start_chinese()?
        };
        if locale == "zh-CN" {
            wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
        }
        new_tex(&mut app)?;
        assert_eq!(text(&app, TOGGLE), toggle);
        open_outline(&mut app)?;
        wait_text(&mut app, "id:tex-outline-empty", empty)?;
        assert_eq!(text(&app, PANEL), toggle);

        go_home(&mut app)?;
        new_tex(&mut app)?;
        let mut body = String::from("\\section{源文}\n");
        for index in 0..512 {
            body.push_str(&format!("\\section{{s{index}}}\n"));
        }
        paste(&mut app, &body)?;
        open_outline(&mut app)?;
        wait_text(&mut app, &item(0), "\\section{源文}")?;
        assert_eq!(text(&app, &item(511)), "\\section{s510}");
        wait_text(&mut app, "id:tex-outline-truncated", truncated)?;
        assert!(!present(&app, &item(512))?);
        assert_eq!(text(&app, PANEL), toggle);
    }
    Ok(())
}

fn long_fixture() -> String {
    let mut body = String::from("\\part{部}\n");
    let long = "章".repeat(80);
    body.push_str(&format!("\\chapter{{{long}}}\n"));
    body.push_str("\\section{短}\n\\subsection{小}\n");
    body.push_str(
        "\\input{chapters/a-very-long-included-file-name-that-must-wrap-without-horizontal-overflow}\n",
    );
    for index in 0..12 {
        body.push_str(&format!("\\section{{entry {index}}}\n"));
    }
    body
}

#[test]
fn outline_layout_fits_420_and_960_with_scroll_wrap_indent_and_usable_editor() -> Result<(), String>
{
    for locale in ["ja", "zh-CN"] {
        let mut app = if locale == "ja" {
            start_japanese_sized(420.0, 640.0)?
        } else {
            start_chinese_sized(420.0, 640.0)?
        };
        new_tex(&mut app)?;
        paste(&mut app, &long_fixture())?;
        open_outline(&mut app)?;
        assert_inside(&app, PANEL, 420.0, 640.0)
            .map_err(|error| format!("{locale} 420 panel {error}"))?;
        for selector in ["id:tex-source-badge", "id:tex-dirty-status", TOGGLE] {
            assert_inside(&app, selector, 420.0, 640.0)
                .map_err(|error| format!("{locale} 420 {selector} {error}"))?;
        }
        let (_, _, _, panel_h) = bounds(&app, PANEL)?;
        assert!(panel_h <= 160.5, "{locale} panel height {panel_h}");
        assert!(panel_h > 0.0);

        let panel = bounds(&app, PANEL)?;
        let mut xs = Vec::new();
        for index in 0..5 {
            let (x, y, w, h) = bounds(&app, &item(index))?;
            assert!(w > 0.0 && h > 0.0, "{locale} item {index} bounds");
            assert!(
                x >= panel.0 - 0.5 && x + w <= panel.0 + panel.2 + 0.5,
                "{locale} item {index} horizontal overflow: {x}+{w} vs {}",
                panel.0 + panel.2
            );
            assert!(y >= panel.1 - 0.5, "{locale} item {index} above panel");
            xs.push(x);
        }
        assert!(
            xs[0] < xs[1] && xs[1] < xs[2] && xs[2] < xs[3],
            "{locale} indentation must grow with depth: {xs:?}"
        );
        assert!(
            (xs[4] - xs[2]).abs() < 0.5,
            "{locale} input and section share depth 2: {xs:?}"
        );
        let long_h = bounds(&app, &item(1))?.3;
        let short_h = bounds(&app, &item(2))?.3;
        assert!(
            long_h > short_h,
            "{locale} long chapter must wrap taller: {long_h} vs {short_h}"
        );
        assert_editor_visible(&app, 420.0, 640.0)
            .map_err(|error| format!("{locale} 420 editor {error}"))?;

        let before = bounds(&app, &item(0))?.1;
        app.scroll(PANEL, nsh_engine::Points(80.0))?;
        let after = bounds(&app, &item(0))?.1;
        assert!(
            after < before - 10.0,
            "{locale} panel must scroll: {before} -> {after}"
        );
        assert_inside(&app, PANEL, 420.0, 640.0)
            .map_err(|error| format!("{locale} 420 scrolled panel {error}"))?;
        assert_editor_visible(&app, 420.0, 640.0)
            .map_err(|error| format!("{locale} 420 scrolled editor {error}"))?;

        let mut wide = if locale == "ja" {
            start_japanese_sized(960.0, 640.0)?
        } else {
            start_chinese_sized(960.0, 640.0)?
        };
        new_tex(&mut wide)?;
        paste(&mut wide, &long_fixture())?;
        open_outline(&mut wide)?;
        assert_inside(&wide, PANEL, 960.0, 640.0)
            .map_err(|error| format!("{locale} 960 panel {error}"))?;
        let (_, _, _, wide_panel_h) = bounds(&wide, PANEL)?;
        assert!(
            (wide_panel_h - 160.0).abs() < 0.5,
            "{locale} 960 panel must keep its max height {wide_panel_h}"
        );
        let mut prev_y = f32::NEG_INFINITY;
        for index in 0..5 {
            let (_, y, _, _) = bounds(&wide, &item(index))?;
            assert!(y >= prev_y, "{locale} 960 item order {index}");
            prev_y = y;
        }
        assert_editor_visible(&wide, 960.0, 640.0)
            .map_err(|error| format!("{locale} 960 editor {error}"))?;
    }
    Ok(())
}

#[test]
fn outline_layout_survives_vertical_pressure_at_420() -> Result<(), String> {
    for locale in ["ja", "zh-CN"] {
        let mut app = if locale == "ja" {
            start_japanese_sized(420.0, 540.0)?
        } else {
            start_chinese_sized(420.0, 540.0)?
        };
        new_tex(&mut app)?;
        paste(&mut app, &long_fixture())?;
        open_outline(&mut app)?;
        assert_inside(&app, PANEL, 420.0, 540.0)?;
        for selector in ["id:tex-source-badge", "id:tex-dirty-status", TOGGLE] {
            assert_inside(&app, selector, 420.0, 540.0)
                .map_err(|error| format!("{locale} pressure {selector} {error}"))?;
        }
        assert_editor_visible(&app, 420.0, 540.0)?;
        let (_, _, _, panel_h) = bounds(&app, PANEL)?;
        assert!(
            panel_h > 0.0 && panel_h < 160.0,
            "{locale} pressure must shrink the panel, got {panel_h}"
        );
        app.scroll(PANEL, nsh_engine::Points(40.0))?;
        assert_inside(&app, PANEL, 420.0, 540.0)?;
        assert_editor_visible(&app, 420.0, 540.0)?;
    }
    Ok(())
}
