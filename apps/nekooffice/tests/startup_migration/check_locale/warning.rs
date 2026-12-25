use super::*;

#[test]
fn check_summary_paths_warnings_and_details_stay_english_in_ja_and_zh_cn() -> Result<(), String> {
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
            INDETERMINATE_SUMMARY
        );
        assert!(
            view_text(&app, "id:data-location-warning").contains("Ignored relative XDG_DATA_HOME")
        );
        assert!(view_text(&app, "id:data-location-detail-config").contains("HOME"));
        assert!(
            view_text(&app, "id:data-location-config-failed")
                .contains("Data location configuration")
        );
    }
    Ok(())
}
