use super::*;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

fn assert_localized_row_labels(app: &Headless, res: &ResolvedCatalog) -> Result<(), String> {
    for (row, id) in [
        ("nekooffice", MessageId::DataLocationRowNekoOffice),
        ("dev.nekowite.app", MessageId::DataLocationRowLegacy),
        (
            "nekooffice.migration",
            MessageId::DataLocationRowMigrationMarker,
        ),
    ] {
        let row_text = view_text(app, &format!("id:data-location-row-{row}"));
        let expected = copy(res, id);
        assert!(
            row_text.contains(&expected),
            "{row}: {row_text:?} missing {expected:?}"
        );
    }
    Ok(())
}

fn assert_confirm_paths(app: &Headless, base_path: &str) -> Result<(), String> {
    for row in ["nekooffice", "dev.nekowite.app", "nekooffice.migration"] {
        assert_eq!(
            view_text(app, &format!("id:data-location-path-{row}")),
            format!("{base_path}/{row}"),
            "{row}"
        );
    }
    Ok(())
}

fn assert_statuses(
    app: &mut Headless,
    res: &ResolvedCatalog,
    statuses: [(&str, MessageId); 3],
) -> Result<(), String> {
    for (row, id) in statuses {
        wait_text(
            app,
            &format!("id:data-location-status-{row}"),
            &copy(res, id),
        )?;
    }
    Ok(())
}

const ABSENT_STATUSES: [(&str, MessageId); 3] = [
    ("nekooffice", MessageId::DataLocationStatusAbsent),
    ("dev.nekowite.app", MessageId::DataLocationStatusAbsent),
    ("nekooffice.migration", MessageId::DataLocationStatusAbsent),
];

#[test]
fn confirm_copy_is_localized_for_both_modes_in_all_six_locales() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let base = fresh_base("locale-confirm-create");
        let base_path = base_string(&base);
        let port = FakeVerifiedRootPort::new(Vec::new(), Vec::new(), Vec::new());
        let (mut app, probe) =
            fixed_start_with_probe(locale, &base_path, all_absent_script(), port.clone(), 960.0)?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:data-location-summary",
            &copy(&res, MessageId::DataLocationSummaryCheckedTargetsAbsent),
        )?;
        wait_text(
            &mut app,
            CREATE_ACTION,
            &copy(&res, MessageId::VerifiedCreateEntry),
        )?;
        assert!(!app.screen().matches(VERIFY_ACTION)?);
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm-title")?;
        for (selector, id) in [
            (
                "id:verified-root-confirm-title",
                MessageId::VerifiedConfirmCreateTitle,
            ),
            (
                "id:verified-root-confirm-impact",
                MessageId::VerifiedConfirmCreateImpact,
            ),
            (
                "id:verified-root-confirm",
                MessageId::VerifiedActionCreateAndUse,
            ),
            (
                "id:verified-root-confirm-cancel",
                MessageId::DataLocationCancel,
            ),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert_eq!(
            view_text(&app, "id:verified-root-confirm-target"),
            format!("{base_path}/nekooffice")
        );
        assert_localized_row_labels(&app, &res)?;
        assert_confirm_paths(&app, &base_path)?;
        assert_statuses(&mut app, &res, ABSENT_STATUSES)?;
        assert_eq!(
            probe.calls(),
            3,
            "{locale}: confirm must not rerun the probe"
        );
        assert_eq!(port.creates().len(), 0);
        assert_eq!(port.verifies().len(), 0);
        app.press("id:verified-root-confirm-cancel")?;
        wait_present(&mut app, CREATE_ACTION)?;
        assert_eq!(
            probe.calls(),
            3,
            "{locale}: cancel must not rerun the probe"
        );
        assert_eq!(port.creates().len(), 0);
        assert_eq!(port.verifies().len(), 0);

        let base = fresh_base("locale-confirm-verify");
        prepare_existing_root(&base);
        let base_path = base_string(&base);
        let port = FakeVerifiedRootPort::new(Vec::new(), Vec::new(), Vec::new());
        let (mut app, probe) =
            fixed_start_with_probe(locale, &base_path, new_only_script(), port.clone(), 960.0)?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:data-location-status-nekooffice",
            &copy(&res, MessageId::DataLocationStatusPresentUnverified),
        )?;
        wait_text(
            &mut app,
            "id:data-location-summary",
            &copy(
                &res,
                MessageId::DataLocationSummaryNewLocationNeedsVerification,
            ),
        )?;
        wait_text(
            &mut app,
            VERIFY_ACTION,
            &copy(&res, MessageId::VerifiedVerifyEntry),
        )?;
        assert!(!app.screen().matches(CREATE_ACTION)?);
        app.press(VERIFY_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm-title")?;
        for (selector, id) in [
            (
                "id:verified-root-confirm-title",
                MessageId::VerifiedConfirmVerifyTitle,
            ),
            (
                "id:verified-root-confirm-impact",
                MessageId::VerifiedConfirmVerifyImpact,
            ),
            (
                "id:verified-root-confirm",
                MessageId::VerifiedActionVerifyAndUse,
            ),
            (
                "id:verified-root-confirm-cancel",
                MessageId::DataLocationCancel,
            ),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert_eq!(
            view_text(&app, "id:verified-root-confirm-target"),
            format!("{base_path}/nekooffice")
        );
        assert_localized_row_labels(&app, &res)?;
        assert_confirm_paths(&app, &base_path)?;
        assert_statuses(
            &mut app,
            &res,
            [
                ("nekooffice", MessageId::DataLocationStatusPresentUnverified),
                ("dev.nekowite.app", MessageId::DataLocationStatusAbsent),
                ("nekooffice.migration", MessageId::DataLocationStatusAbsent),
            ],
        )?;
        assert_eq!(
            probe.calls(),
            3,
            "{locale}: confirm must not rerun the probe"
        );
        assert_eq!(port.creates().len(), 0);
        assert_eq!(port.verifies().len(), 0);
        app.press("id:verified-root-confirm-cancel")?;
        wait_present(&mut app, VERIFY_ACTION)?;
        assert_eq!(
            probe.calls(),
            3,
            "{locale}: cancel must not rerun the probe"
        );
        assert_eq!(port.creates().len(), 0);
        assert_eq!(port.verifies().len(), 0);
    }
    Ok(())
}

#[test]
fn live_switch_updates_confirm_running_outcome_and_persistent_without_state_change()
-> Result<(), String> {
    let (en, ja, zh) = (resolved("en"), resolved("ja"), resolved("zh-CN"));
    let base = fresh_base("locale-live");
    let base_path = base_string(&base);
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = VerifiedGate::new();
    let _release = VerifiedReleaseOnDrop(gate.clone());
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Blocked {
            gate: gate.clone(),
            reply: Reply::RealIgnoringCancel,
        }],
        Vec::new(),
        vec![CheckStep::Immediate(CheckReply::Stale)],
    );
    let (mut app, probe) = start_verified_with_probe(
        Arc::new(MutableLocale {
            tag: tag.clone(),
            calls: calls.clone(),
        }),
        &base_path,
        all_absent_script(),
        port.clone(),
        960.0,
    )?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        CREATE_ACTION,
        &copy(&en, MessageId::VerifiedCreateEntry),
    )?;
    app.press(CREATE_ACTION)?;
    wait_text(
        &mut app,
        "id:verified-root-confirm-title",
        &copy(&en, MessageId::VerifiedConfirmCreateTitle),
    )?;
    assert_localized_row_labels(&app, &en)?;
    assert_confirm_paths(&app, &base_path)?;
    assert_statuses(&mut app, &en, ABSENT_STATUSES)?;
    assert_eq!(probe.calls(), 3);
    assert_eq!(port.creates().len(), 0);
    assert_eq!(port.verifies().len(), 0);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:verified-root-confirm-title",
        &copy(&ja, MessageId::VerifiedConfirmCreateTitle),
    )?;
    wait_text(
        &mut app,
        "id:verified-root-confirm-impact",
        &copy(&ja, MessageId::VerifiedConfirmCreateImpact),
    )?;
    wait_text(
        &mut app,
        "id:verified-root-confirm",
        &copy(&ja, MessageId::VerifiedActionCreateAndUse),
    )?;
    assert_localized_row_labels(&app, &ja)?;
    assert_confirm_paths(&app, &base_path)?;
    assert_statuses(&mut app, &ja, ABSENT_STATUSES)?;
    assert_eq!(
        view_text(&app, "id:verified-root-confirm-target"),
        format!("{base_path}/nekooffice")
    );
    button_text(
        &app,
        "id:verified-root-confirm-cancel",
        &copy(&ja, MessageId::DataLocationCancel),
    );
    assert_eq!(probe.calls(), 3, "live switch must not rerun the probe");
    assert_eq!(port.creates().len(), 0);
    assert_eq!(port.verifies().len(), 0);
    app.press("id:verified-root-confirm")?;
    wait_text(
        &mut app,
        "id:verified-root-running-title",
        &copy(&ja, MessageId::VerifiedRunningTitle),
    )?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:verified-root-running-title",
        &copy(&zh, MessageId::VerifiedRunningTitle),
    )?;
    wait_text(
        &mut app,
        "id:verified-root-running-message",
        &copy(&zh, MessageId::VerifiedRunningMessage),
    )?;
    switch_to(&tag, &mut app, "ja")?;
    gate.release();
    wait_text(
        &mut app,
        "id:verified-root-result-kind",
        &copy(&ja, MessageId::StartupKindAuthorized),
    )?;
    wait_text(
        &mut app,
        READY_STATUS,
        &copy(&ja, MessageId::VerifiedReadyStatus),
    )?;
    button_text(&app, RECHECK, &copy(&ja, MessageId::VerifiedRecheck));
    assert_eq!(
        view_text(&app, READY_TARGET),
        format!("{base_path}/nekooffice")
    );
    assert_eq!(port.creates().len(), 1);
    assert_eq!(port.verifies().len(), 0);
    assert_eq!(probe.calls(), 3);
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:verified-root-result-kind",
        &copy(&zh, MessageId::StartupKindAuthorized),
    )?;
    wait_text(
        &mut app,
        READY_STATUS,
        &copy(&zh, MessageId::VerifiedReadyStatus),
    )?;
    button_text(&app, RECHECK, &copy(&zh, MessageId::VerifiedRecheck));
    app.press(RECHECK)?;
    wait_text(
        &mut app,
        INVALID_STATUS,
        &copy(&zh, MessageId::VerifiedInvalidStatus),
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        INVALID_STATUS,
        &copy(&ja, MessageId::VerifiedInvalidStatus),
    )?;
    assert!(calls.load(Ordering::SeqCst) >= 3);
    Ok(())
}
