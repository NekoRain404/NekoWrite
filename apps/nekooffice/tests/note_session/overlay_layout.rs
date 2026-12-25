use super::*;
use nsh_core::PasteEvent;

use nekooffice_app::startup_migration::app_root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};

fn start_sized(locale: &'static str, width: f32) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(Arc::new(FixedLocale(locale)))
        .with_default_history_access(crate::history_fixture::fake_history());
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
    Ok(app)
}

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

fn assert_row_order(app: &Headless, selectors: &[&str]) -> Result<(), String> {
    let mut previous_y = f32::NEG_INFINITY;
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("{selector} has no layout"))?;
        assert!(
            layout.bounds.origin.y.0 >= previous_y - 0.5,
            "{selector} out of order: {layout:?}"
        );
        previous_y = layout.bounds.origin.y.0;
    }
    Ok(())
}

const LONG_TITLE: &str = "a-very-long-unbroken-title-that-must-wrap-without-overflowing-the-panel-inside-narrow-layout.md";

fn title_label(locale: &str) -> &'static str {
    match locale {
        "ja" => "タイトル",
        "zh-CN" => "标题",
        "es" => "Título",
        _ => "Title",
    }
}

fn assert_overlay_layout(locale: &'static str, width: f32) -> Result<(), String> {
    let mut app = start_sized(locale, width)?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    let body = format!("needle one\nneedle two\n{}", "x".repeat(120));
    app.paste("id:note-editor", &PasteEvent::new(body))?;
    super::rename::begin_rename(&mut app)?;
    super::rename::set_rename_text(&mut app, LONG_TITLE)?;
    app.press("id:note-rename-confirm")?;
    wait_text(&mut app, "id:note-doc-title", LONG_TITLE)?;
    super::rename::assert_rename_form_closed(&app, LONG_TITLE)?;
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    assert_inside(&app, "id:note-search-empty", width, 640.0)
        .map_err(|error| format!("{locale} search empty {error}"))?;
    app.type_text("id:note-search-input", "x")?;
    for selector in [
        "id:note-search-input",
        "id:note-search-clear",
        "id:note-search-close",
        "id:note-search-count",
        "id:note-search-results",
        "id:note-search-result-1",
        "id:note-search-result-title-1",
        "id:note-search-result-position-1",
        "id:note-search-result-snippet-1",
    ] {
        assert_inside(&app, selector, width, 640.0)
            .map_err(|error| format!("{locale} search {error}"))?;
    }
    for _ in 0..30 {
        app.press_key("down")?;
    }
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-31")?)
    );
    assert_inside(&app, "id:note-search-result-31", width, 640.0)
        .map_err(|error| format!("{locale} scrolled row {error}"))?;
    let results = app
        .screen()
        .layout("id:note-search-results")?
        .expect("results layout")
        .bounds;
    let row = app
        .screen()
        .layout("id:note-search-result-31")?
        .expect("row layout");
    assert!(
        row.bounds.origin.y.0 >= results.origin.y.0 - 0.5
            && row.bounds.origin.y.0 + row.bounds.size.height.0
                <= results.origin.y.0 + results.size.height.0 + 0.5,
        "{locale} scrolled row outside results: row={:?} results={results:?}",
        row.bounds
    );
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "unbroken")?;
    assert_eq!(
        view_text(&app, "id:note-search-result-position-1"),
        title_label(locale)
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        format!("#1 {LONG_TITLE}")
    );
    for selector in [
        "id:note-search-count",
        "id:note-search-result-1",
        "id:note-search-result-title-1",
        "id:note-search-result-position-1",
        "id:note-search-result-snippet-1",
    ] {
        assert_inside(&app, selector, width, 640.0)
            .map_err(|error| format!("{locale} title hit {error}"))?;
    }
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "zzz")?;
    assert_inside(&app, "id:note-search-no-results", width, 640.0)
        .map_err(|error| format!("{locale} no-results {error}"))?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;

    app.press_key("mod+shift+p")?;
    app.wait_for("id:command-palette")?;
    for selector in [
        "id:command-palette-input",
        "id:command-palette-close",
        "id:command-palette-results",
        "id:command-palette-item-note.new-md",
        "id:command-palette-item-note.save",
        "id:command-palette-item-note.close-tab",
        "id:command-palette-item-note.search-tabs",
    ] {
        assert_inside(&app, selector, width, 640.0)
            .map_err(|error| format!("{locale} palette {error}"))?;
    }
    assert_row_order(
        &app,
        &[
            "id:command-palette-item-note.new-md",
            "id:command-palette-item-note.save",
            "id:command-palette-item-note.close-tab",
            "id:command-palette-item-note.search-tabs",
        ],
    )?;
    app.type_text("id:command-palette-input", "zzz")?;
    assert_inside(&app, "id:command-palette-empty", width, 640.0)
        .map_err(|error| format!("{locale} palette empty {error}"))?;
    app.press_key("escape")?;
    app.wait_for_gone("id:command-palette", std::time::Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn localized_overlays_fit_at_420_in_ja_zh_and_spanish() -> Result<(), String> {
    for locale in ["ja", "zh-CN", "es"] {
        assert_overlay_layout(locale, 420.0)?;
    }
    Ok(())
}

#[test]
fn localized_overlays_keep_960_layout_order_and_bounds() -> Result<(), String> {
    assert_overlay_layout("ja", 960.0)?;
    Ok(())
}
