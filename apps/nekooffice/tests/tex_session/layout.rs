use super::support::*;
use super::*;

const TOOLBAR: [&str; 4] = [
    "id:tex-source-badge",
    "id:tex-dirty-status",
    "id:tex-undo",
    "id:tex-redo",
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
    assert_inside(&app, "id:tex-edit-error", width, 640.0)
        .map_err(|error| format!("{locale} error {error}"))?;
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
