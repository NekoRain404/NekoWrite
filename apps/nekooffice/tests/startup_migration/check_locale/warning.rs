use super::*;
use nekooffice_localization::MessageId;

#[test]
fn check_config_summary_and_row_label_localize_while_warning_path_and_detail_stay_english()
-> Result<(), String> {
    for locale in ["ja", "zh-CN"] {
        let copy = expected(locale);
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some(OsString::from("relative/xdg")),
            home: None,
        });
        let probe = Arc::new(ScriptedProbe::new(Vec::new()));
        let mut app = start_locale(
            AppProps::new(plan, probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, "id:data-location-warning")?;
        wait_text(&mut app, &status("config"), copy.failed)?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            translated(locale, MessageId::DataLocationSummaryIndeterminate)
        );
        assert!(
            view_text(&app, "id:data-location-warning").contains("Ignored relative XDG_DATA_HOME")
        );
        assert!(view_text(&app, "id:data-location-detail-config").contains("HOME"));
        assert!(
            view_text(&app, "id:data-location-config-failed")
                .contains(&translated(locale, MessageId::DataLocationRowConfiguration))
        );
    }
    Ok(())
}
