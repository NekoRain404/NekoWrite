use super::*;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Message, MessageId, ResolvedCatalog};

fn res(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

#[test]
fn ja_zh_cn_migration_surfaces_localize_fixed_copy_and_keep_dynamic_data_english()
-> Result<(), String> {
    for locale in ["ja", "zh-CN"] {
        let res = res(locale);
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:legacy-preview-action",
            &copy(&res, MessageId::DataLocationPreviewLegacy),
        )?;
        app.press("id:legacy-preview-action")?;
        wait_present(&mut app, "id:legacy-preview-title")?;
        for (selector, id) in [
            ("id:legacy-preview-title", MessageId::LegacyPreviewTitle),
            ("id:legacy-preview-note", MessageId::LegacyPreviewNote),
            (
                "id:legacy-preview-root-label",
                MessageId::StartupLegacyFolderUnverified,
            ),
            (
                "id:legacy-preview-boundary",
                MessageId::LegacyPreviewBoundary,
            ),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert!(view_text(&app, "id:legacy-preview-root").contains("dev.nekowite.app"));

        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:migration-intent-action",
            &copy(&res, MessageId::MigrationIntentAction),
        )?;
        app.press("id:migration-intent-action")?;
        wait_present(&mut app, "id:migration-intent-confirm-title")?;
        for (selector, id) in [
            (
                "id:migration-intent-confirm-title",
                MessageId::MigrationIntentConfirmTitle,
            ),
            (
                "id:migration-intent-confirm-note",
                MessageId::MigrationIntentConfirmNote,
            ),
            (
                "id:migration-intent-source-label",
                MessageId::StartupLegacyFolderUnverified,
            ),
            (
                "id:migration-intent-target-label",
                MessageId::MigrationIntentTargetLabel,
            ),
            (
                "id:migration-intent-marker-label",
                MessageId::MigrationIntentMarkerLabel,
            ),
            (
                "id:migration-intent-impact",
                MessageId::MigrationIntentImpact,
            ),
            (
                "id:migration-intent-confirm",
                MessageId::MigrationIntentConfirmAction,
            ),
            (
                "id:migration-intent-confirm-cancel",
                MessageId::DataLocationCancel,
            ),
            ("id:data-location-close", MessageId::Close),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert!(view_text(&app, "id:migration-intent-source").contains("dev.nekowite.app"));
        assert!(view_text(&app, "id:migration-intent-target").contains("nekooffice"));

        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Marker)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:reconciliation-action",
            &copy(&res, MessageId::DataLocationReviewIntent),
        )?;
        app.press("id:reconciliation-action")?;
        wait_present(&mut app, "id:reconciliation-panel")?;
        for (selector, id) in [
            ("id:reconciliation-title", MessageId::ReconciliationTitle),
            ("id:reconciliation-note", MessageId::ReconciliationNote),
            (
                "id:reconciliation-current-source-label",
                MessageId::ReconciliationCurrentSourceLabel,
            ),
            (
                "id:reconciliation-current-target-label",
                MessageId::ReconciliationCurrentTargetLabel,
            ),
            (
                "id:reconciliation-marker-label",
                MessageId::ReconciliationMarkerLabel,
            ),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert!(view_text(&app, "id:reconciliation-marker-path").contains("nekooffice.migration"));
    }
    Ok(())
}
