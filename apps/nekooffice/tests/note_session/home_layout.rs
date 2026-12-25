use super::*;
use std::sync::Arc;

use nekooffice_app::startup_migration::app_root;
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use super::open_disk::{
    FakeExistingPort, FakePort, FakeReadPort, FakeReplacePort, ReadStep, choose_paths,
    fixture_snapshot, unique_dir,
};
use nekooffice_platform::SelectedFileReadOutcome;

fn start_sized(locale: &'static str, width: f32, steps: Vec<ReadStep>) -> Result<Headless, String> {
    start_sized_with(locale, width, steps, None, false)
}

fn start_sized_with(
    locale: &'static str,
    width: f32,
    steps: Vec<ReadStep>,
    documents: Option<u64>,
    refusal: bool,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let read = FakeReadPort::new(steps);
    let mut props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(Arc::new(FixedLocale(locale)))
        .with_default_history_access(crate::history_fixture::fake_history())
        .with_selected_file_port(Arc::new(FakePort::new(Vec::new())))
        .with_existing_file_port(Arc::new(FakeExistingPort::new(Vec::new())))
        .with_existing_file_replace_port(Arc::new(FakeReplacePort::new(Vec::new())))
        .with_selected_file_read_port(Arc::new(read));
    if let Some(documents) = documents {
        props = props.with_note_sequence_seed(documents, 0);
    }
    if refusal {
        props = props.with_note_edit_refusal_probe();
    }
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    app.answer_picks_myself();
    Ok(app)
}

fn assert_inside(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} hidden/clipped at {width}: {layout:?}"
    );
    let b = layout.bounds;
    assert!(
        b.size.width.0 > 0.0 && b.size.height.0 > 0.0,
        "{selector} zero size: {b:?}"
    );
    assert!(
        b.origin.x.0 >= -0.5
            && b.origin.y.0 >= -0.5
            && b.origin.x.0 + b.size.width.0 <= width + 0.5
            && b.origin.y.0 + b.size.height.0 <= 640.5,
        "{selector} outside {width}x640: {b:?}"
    );
    Ok(())
}

fn assert_scroll_reachable(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(!layout.hidden, "{selector} hidden at {width}");
    let b = layout.bounds;
    assert!(
        b.size.width.0 > 0.0 && b.size.height.0 > 0.0,
        "{selector} zero size: {b:?}"
    );
    assert!(
        b.origin.x.0 >= -0.5 && b.origin.x.0 + b.size.width.0 <= width + 0.5,
        "{selector} horizontally outside {width}: {b:?}"
    );
    let key = selector.strip_prefix("id:").unwrap_or(selector);
    let nodes = app.screen().layout_nodes();
    let Some(node) = nodes.iter().find(|n| n.test_id.as_deref() == Some(key)) else {
        return Err(format!("{selector} missing from layout nodes"));
    };
    let mut parent = node.parent;
    while let Some(p) = nodes.iter().find(|n| n.id == parent) {
        if p.clips || p.scroll.is_some() {
            let left = b.origin.x.0.max(p.bounds.origin.x.0);
            let top = b.origin.y.0.max(p.bounds.origin.y.0);
            let right =
                (b.origin.x.0 + b.size.width.0).min(p.bounds.origin.x.0 + p.bounds.size.width.0);
            let bottom =
                (b.origin.y.0 + b.size.height.0).min(p.bounds.origin.y.0 + p.bounds.size.height.0);
            assert!(
                right > left && bottom > top,
                "{selector} is not reachable inside its scroll viewport: {b:?} vs {:?}",
                p.bounds
            );
            return Ok(());
        }
        parent = p.parent;
    }
    assert_inside(app, selector, width)
}

fn assert_editor_layout(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    if width >= 960.0 {
        assert_inside(app, selector, width)
    } else {
        assert_scroll_reachable(app, selector, width)
    }
}

fn assert_row_order(app: &Headless, selectors: &[&str]) -> Result<(), String> {
    let mut previous: Option<(f32, f32)> = None;
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("{selector} has no layout"))?;
        assert!(
            !layout.hidden && !layout.clipped,
            "{selector} hidden/clipped in row: {layout:?}"
        );
        let origin = layout.bounds.origin;
        let center_y = origin.y.0 + layout.bounds.size.height.0 / 2.0;
        let now = (origin.x.0, center_y);
        if let Some(prev) = previous {
            assert!(
                (prev.1 - now.1).abs() < 0.5,
                "{selector} must stay on one line: prev={prev:?} now={now:?}"
            );
            assert!(
                now.0 > prev.0,
                "{selector} must keep order: prev={prev:?} now={now:?}"
            );
        }
        previous = Some(now);
    }
    Ok(())
}

fn picked(name: &str, bytes: &[u8]) -> PickedFile {
    PickedFile::new(name, "text/markdown", ImageData::new(bytes.to_vec()))
}

fn scroll_down(app: &mut Headless, selector: &str) {
    let _ = app.scroll(selector, nsh_engine::Points(10_000.0));
}

fn scroll_home_bottom(app: &mut Headless) {
    scroll_down(app, "id:note-home-open-file");
}

fn check_home_and_copy(locale: &'static str, width: f32) -> Result<(), String> {
    let mut app = start_sized(locale, width, Vec::new())?;
    app.wait_for("id:page-home")?;
    for selector in [
        "id:note-home-notice",
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-new-latex",
    ] {
        assert_inside(&app, selector, width)?;
    }
    if width >= 960.0 {
        assert_row_order(
            &app,
            &[
                "id:note-home-new-md",
                "id:note-home-new-mdx",
                "id:note-home-new-latex",
            ],
        )?;
    }

    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    for selector in [
        "id:note-tab-1",
        "id:note-doc-title",
        "id:note-revision",
        "id:note-dirty-status",
        "id:note-trash-open",
    ] {
        assert_inside(&app, selector, width)?;
    }
    if width >= 960.0 {
        assert_row_order(
            &app,
            &[
                "id:note-doc-title",
                "id:note-dirty-status",
                "id:note-revision",
                "id:note-trash-open",
            ],
        )?;
    }
    assert_editor_layout(&app, "id:note-editor", width)?;
    scroll_down(&mut app, "id:note-memory-source");
    assert_editor_layout(&app, "id:note-memory-source-title", width)?;

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert_inside(&app, "id:note-templates-notice", width)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;

    scroll_down(&mut app, "id:note-home-notice");
    for selector in ["id:note-home-open-disk-file", "id:note-home-open-file"] {
        assert_inside(&app, selector, width)?;
    }
    if width >= 960.0 {
        assert_row_order(
            &app,
            &["id:note-home-open-disk-file", "id:note-home-open-file"],
        )?;
    }

    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    scroll_home_bottom(&mut app);
    assert_inside(&app, "id:note-open-pending", width)?;
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        match locale {
            "ja" => "ファイルが選択されなかったため、タブは追加されませんでした。",
            "zh-CN" => "未选择文件；未添加标签页。",
            "zh-TW" => "未選取檔案；未新增分頁。",
            "ko" => "파일을 선택하지 않아 탭을 추가하지 않았습니다.",
            "es" => "No se seleccionó ningún archivo; no se añadió ninguna pestaña.",
            _ => "No file was selected; no tab was added.",
        },
    )?;
    scroll_home_bottom(&mut app);
    assert_inside(&app, "id:note-open-status", width)?;

    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("bad.txt", b"x")])?;
    app.wait_for("id:note-open-error")?;
    scroll_home_bottom(&mut app);
    assert_inside(&app, "id:note-open-error", width)?;

    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("copy.md", b"copy body")])?;
    app.wait_for("id:note-editor")?;
    for selector in [
        "id:note-open-copy-notice",
        "id:note-tab-2",
        "id:note-doc-title",
        "id:note-revision",
    ] {
        assert_inside(&app, selector, width)?;
    }
    assert_editor_layout(&app, "id:note-editor", width)?;
    Ok(())
}

fn check_disk_notice(locale: &'static str, width: f32) -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "doc.md", b"disk body");
    let mut app = start_sized(
        locale,
        width,
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
    )?;
    app.wait_for("id:page-home")?;
    scroll_down(&mut app, "id:note-home-notice");
    choose_paths(&mut app, vec![path.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    for selector in [
        "id:note-open-disk-notice",
        "id:note-tab-1",
        "id:note-doc-title",
        "id:note-revision",
        "id:note-dirty-status",
    ] {
        assert_inside(&app, selector, width)?;
    }
    assert_editor_layout(&app, "id:note-editor", width)?;
    scroll_down(&mut app, "id:note-memory-source");
    assert_editor_layout(&app, "id:note-memory-source-title", width)?;
    Ok(())
}

fn check_new_failed_layout(locale: &'static str, width: f32) -> Result<(), String> {
    let mut app = start_sized_with(locale, width, Vec::new(), Some(u64::MAX), false)?;
    app.wait_for("id:page-home")?;
    app.scroll("id:note-home-notice", nsh_engine::Points(10_000.0))
        .ok();
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-new-failed")?;
    scroll_home_bottom(&mut app);
    assert_inside(&app, "id:note-new-failed", width)?;
    Ok(())
}

fn check_edit_error_layout(locale: &'static str, width: f32) -> Result<(), String> {
    let mut app = start_sized_with(locale, width, Vec::new(), None, true)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.type_text("id:note-editor", "x")?;
    app.wait_for("id:note-edit-error")?;
    assert_editor_layout(&app, "id:note-edit-error", width)?;
    Ok(())
}

#[test]
fn home_and_editor_layout_fits_six_locales_at_420_and_960() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        for width in [420.0_f32, 960.0] {
            check_home_and_copy(locale, width)?;
            check_disk_notice(locale, width)?;
            check_new_failed_layout(locale, width)?;
            check_edit_error_layout(locale, width)?;
        }
    }
    Ok(())
}
