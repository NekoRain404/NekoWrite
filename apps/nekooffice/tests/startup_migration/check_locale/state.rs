use super::*;
use nekooffice_localization::{Message, MessageId};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, MIGRATION_MARKER_LABEL};
use nekooffice_migration::{
    LEGACY_CANDIDATE_ID, LEGACY_CANDIDATE_LABEL, NEKOFFICE_CANDIDATE_ID, NEKOFFICE_CANDIDATE_LABEL,
};
use std::sync::Arc;

fn assert_summary(
    locale: &'static str,
    script: Vec<ScriptedCall>,
    summary: MessageId,
) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:data-location-summary",
        &translated(locale, summary),
    )?;
    Ok(())
}

fn assert_row_labels(app: &Headless, locale: &str) -> Result<(), String> {
    for (row, label_id) in [
        (NEW_ID, MessageId::DataLocationRowNekoOffice),
        (LEGACY_ID, MessageId::DataLocationRowLegacy),
        (MARKER_ID, MessageId::DataLocationRowMigrationMarker),
    ] {
        let row_text = view_text(app, &format!("id:data-location-row-{row}"));
        assert!(
            row_text.contains(&translated(locale, label_id)),
            "{locale} {row}: {row_text}"
        );
    }
    Ok(())
}

#[test]
fn summary_states_localize_in_six_locales() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        assert_summary(
            locale,
            fixture_script(Fixture::Legacy),
            MessageId::DataLocationSummaryLegacyLocationNeedsMigrationReview,
        )?;
        assert_summary(
            locale,
            fixture_script(Fixture::Marker),
            MessageId::DataLocationSummaryReconciliationRequired,
        )?;
        assert_summary(
            locale,
            fixture_script(Fixture::AllAbsent),
            MessageId::DataLocationSummaryCheckedTargetsAbsent,
        )?;
        assert_summary(
            locale,
            fixture_script(Fixture::NewPresent),
            MessageId::DataLocationSummaryNewLocationNeedsVerification,
        )?;
        assert_summary(
            locale,
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            MessageId::DataLocationSummaryConflictCheckRequired,
        )?;
        assert_summary(
            locale,
            vec![
                ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            MessageId::DataLocationSummaryIndeterminate,
        )?;
    }
    Ok(())
}

#[test]
fn checking_summary_and_all_row_labels_localize_with_english_paths() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let gate = CallGate::new();
        let probe = Arc::new(ScriptedProbe::new(vec![
            ScriptedCall::Blocked {
                gate: gate.clone(),
                outcome: Outcome::Present,
            },
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ]));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:data-location-summary",
            &translated(locale, MessageId::DataLocationSummaryChecking),
        )?;
        assert_row_labels(&app, locale)?;
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            format!("{LEGACY_BASE}/{NEW_ID}")
        );
        gate.release();
        wait_text(
            &mut app,
            "id:data-location-status-nekooffice",
            &translated(locale, MessageId::DataLocationStatusPresentUnverified),
        )?;
        wait_text(
            &mut app,
            "id:data-location-summary",
            &translated(
                locale,
                MessageId::DataLocationSummaryNewLocationNeedsVerification,
            ),
        )?;
    }
    Ok(())
}

#[test]
fn english_row_labels_match_migration_constants() {
    let en = resolved("en");
    let render = |id: MessageId| en.render(&Message::new(id)).expect("render");
    assert_eq!(
        render(MessageId::DataLocationRowNekoOffice),
        NEKOFFICE_CANDIDATE_LABEL
    );
    assert_eq!(
        render(MessageId::DataLocationRowLegacy),
        LEGACY_CANDIDATE_LABEL
    );
    assert_eq!(
        render(MessageId::DataLocationRowMigrationMarker),
        MIGRATION_MARKER_LABEL
    );
    assert_eq!(
        render(MessageId::DataLocationRowConfiguration),
        "Data location configuration"
    );
    assert_eq!(NEKOFFICE_CANDIDATE_ID, "nekooffice");
    assert_eq!(LEGACY_CANDIDATE_ID, "dev.nekowite.app");
    assert_eq!(MIGRATION_MARKER_ID, "nekooffice.migration");
}

#[test]
fn busy_and_generation_overflow_localize_summary_rows_and_status_but_keep_english_details()
-> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale("ja")),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:data-location-summary",
        &translated("ja", MessageId::DataLocationSummaryIndeterminate),
    )?;
    for row in [NEW_ID, LEGACY_ID, MARKER_ID] {
        wait_text(
            &mut app,
            &status(row),
            &translated("ja", MessageId::DataLocationStatusFailed),
        )?;
        wait_detail(&mut app, row, BUSY_DETAIL)?;
    }
    assert_row_labels(&app, "ja")?;
    assert_eq!(probe.calls(), 1);

    gate.release();
    retry_until_probe_call(&mut app, &probe, 4)?;
    wait_text(
        &mut app,
        "id:data-location-summary",
        &translated(
            "ja",
            MessageId::DataLocationSummaryNewLocationNeedsVerification,
        ),
    )?;

    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let props = AppProps::with_initial_generation(valid_plan(), probe_arc(&probe), u64::MAX);
    let mut app = start_locale(props, Arc::new(FixedLocale("es")), 960.0)?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:data-location-summary",
        &translated("es", MessageId::DataLocationSummaryIndeterminate),
    )?;
    for row in [NEW_ID, LEGACY_ID, MARKER_ID] {
        wait_text(
            &mut app,
            &status(row),
            &translated("es", MessageId::DataLocationStatusFailed),
        )?;
        wait_detail(&mut app, row, OVERFLOW_DETAIL)?;
    }
    assert_row_labels(&app, "es")?;
    assert_eq!(probe.calls(), 0);
    Ok(())
}
