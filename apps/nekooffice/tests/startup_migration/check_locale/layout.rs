use super::*;
use nekooffice_localization::MessageId;

fn assert_in_viewport(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("missing layout {selector}"))?;
    if layout.hidden || layout.clipped {
        return Err(format!(
            "{selector} hidden/clipped bounds={:?}",
            layout.bounds
        ));
    }
    let b = layout.bounds;
    if b.origin.x.0 < 0.0 || b.origin.y.0 < 0.0 {
        return Err(format!("{selector} negative origin: {b:?}"));
    }
    if b.origin.x.0 + b.size.width.0 > width {
        return Err(format!("{selector} width overflow: {b:?}"));
    }
    if b.origin.y.0 + b.size.height.0 > 640.0 {
        return Err(format!("{selector} height overflow: {b:?}"));
    }
    Ok(())
}

#[test]
fn legacy_and_reconciliation_420px_visible_footer_sets_fit_and_keep_order() -> Result<(), String> {
    for (fixture, visible) in [
        (
            Fixture::Legacy,
            vec![
                "id:legacy-preview-action",
                "id:migration-intent-action",
                "id:data-location-copy-report",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ],
        ),
        (
            Fixture::Marker,
            vec![
                "id:reconciliation-action",
                "id:data-location-copy-report",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ],
        ),
    ] {
        for locale in ["ja", "es"] {
            let probe = Arc::new(ScriptedProbe::new(fixture_script(fixture)));
            let mut app = start_locale(
                AppProps::new(valid_plan(), probe_arc(&probe)),
                Arc::new(FixedLocale(locale)),
                420.0,
            )?;
            app.wait_for("id:check-data-locations")?;
            open_panel(&mut app)?;
            wait_present(&mut app, "id:data-location-copy-report")?;
            assert_eq!(visible_footer(&app)?, visible, "{locale}");
            assert_in_viewport(&app, "id:data-location-panel", 420.0)?;
            for selector in &visible {
                assert_in_viewport(&app, selector, 420.0)?;
            }
            assert_visual_order(&app, &visible)?;
        }
    }
    Ok(())
}

#[test]
fn localized_summary_rows_and_requested_feedback_fit_420_and_960() -> Result<(), String> {
    for locale in ["ja", "es"] {
        for width in [420.0_f32, 960.0_f32] {
            let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
            let mut app = start_locale(
                AppProps::new(valid_plan(), probe_arc(&probe)),
                Arc::new(FixedLocale(locale)),
                width,
            )?;
            app.wait_for("id:check-data-locations")?;
            open_panel(&mut app)?;
            wait_present(&mut app, "id:data-location-copy-report")?;
            wait_text(
                &mut app,
                "id:data-location-copy-report",
                &translated(locale, MessageId::DataLocationCopyReport),
            )?;
            wait_text(
                &mut app,
                "id:data-location-summary",
                &translated(
                    locale,
                    MessageId::DataLocationSummaryLegacyLocationNeedsMigrationReview,
                ),
            )?;
            app.press("id:data-location-copy-report")?;
            wait_text(
                &mut app,
                "id:diagnostic-copy-status",
                &translated(locale, MessageId::DataLocationCopyStatusRequested),
            )?;
            let scroll_rows = [
                "id:data-location-row-nekooffice",
                "id:data-location-row-dev.nekowite.app",
                "id:data-location-row-nekooffice.migration",
            ];
            for selector in scroll_rows {
                let layout = app
                    .screen()
                    .layout(selector)?
                    .ok_or_else(|| format!("missing layout {selector}"))?;
                // Rows live in the panel scroll viewport; vertical clipping is
                // expected, but width must stay inside the window.
                assert!(!layout.hidden, "{locale} {width} {selector}");
                let b = layout.bounds;
                assert!(b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0);
                assert!(
                    b.origin.x.0 + b.size.width.0 <= width,
                    "{locale} {width} {selector}: {b:?}"
                );
            }
            for selector in [
                "id:data-location-panel",
                "id:data-location-summary",
                "id:data-location-copy-report",
                "id:diagnostic-copy-status",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ] {
                assert_in_viewport(&app, selector, width)
                    .map_err(|error| format!("{locale} {width}: {error}"))?;
            }
        }
    }
    Ok(())
}
