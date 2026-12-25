use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use nekooffice_localization::MessageId;

#[test]
fn live_switch_cycles_en_zh_ja_es_without_changing_state_or_callbacks() -> Result<(), String> {
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    });
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let mut app = start_locale(AppProps::new(valid_plan(), probe_arc(&probe)), port, 960.0)?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:data-location-panel-title",
        expected("en").title,
    )?;
    wait_text(&mut app, "id:legacy-preview-action", expected("en").preview)?;
    wait_text(
        &mut app,
        "id:data-location-summary",
        &translated(
            "en",
            MessageId::DataLocationSummaryLegacyLocationNeedsMigrationReview,
        ),
    )?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    let path = view_text(&app, &format!("id:data-location-path-{NEW_ID}"));
    let order_before = visible_footer(&app)?;
    assert_eq!(probe.calls(), 3);
    let calls_before = calls.load(Ordering::SeqCst);

    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-status",
        &translated("en", MessageId::DataLocationCopyStatusRequested),
    )?;
    let report = app
        .screen()
        .clipboard()
        .expect("default clipboard report")
        .to_owned();

    for locale in ["zh-CN", "ja", "es", "en"] {
        let copy = expected(locale);
        switch_to(&tag, &mut app, locale)?;
        wait_text(&mut app, "id:data-location-panel-title", copy.title)?;
        wait_text(&mut app, "id:data-location-panel-note", copy.note)?;
        wait_text(&mut app, "id:legacy-preview-action", copy.preview)?;
        wait_text(&mut app, &status(LEGACY_ID), copy.present)?;
        wait_text(
            &mut app,
            "id:data-location-summary",
            &translated(
                locale,
                MessageId::DataLocationSummaryLegacyLocationNeedsMigrationReview,
            ),
        )?;
        for (row, label_id) in [
            (NEW_ID, MessageId::DataLocationRowNekoOffice),
            (LEGACY_ID, MessageId::DataLocationRowLegacy),
            (MARKER_ID, MessageId::DataLocationRowMigrationMarker),
        ] {
            let row_text = view_text(&app, &format!("id:data-location-row-{row}"));
            assert!(
                row_text.contains(&translated(locale, label_id)),
                "{locale} {row}: {row_text}"
            );
        }
        let copy_label = translated(locale, MessageId::DataLocationCopyReport);
        wait_text(&mut app, "id:data-location-copy-report", &copy_label)?;
        assert_eq!(acc_name(&app, "id:data-location-copy-report")?, copy_label);
        wait_text(
            &mut app,
            "id:diagnostic-copy-status",
            &translated(locale, MessageId::DataLocationCopyStatusRequested),
        )?;
        assert_footer(&app, &copy)?;
        assert_eq!(probe.calls(), 3);
        assert!(calls.load(Ordering::SeqCst) > calls_before);
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            path
        );
        assert_eq!(visible_footer(&app)?, order_before);
        assert_eq!(app.screen().clipboard(), Some(report.as_str()));
        assert_visual_order(
            &app,
            &[
                "id:legacy-preview-action",
                "id:data-location-copy-report",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ],
        )?;
    }

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    wait_text(&mut app, "id:check-data-locations", expected("en").title)?;
    Ok(())
}
