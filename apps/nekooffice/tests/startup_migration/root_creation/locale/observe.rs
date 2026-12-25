use super::*;

#[test]
fn observation_running_and_outcome_copy_localize_in_all_six_locales() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let gate = CallGate::new();
        let observe = GatedObservePort::new(gate.clone(), ObserveReply::Indeterminate);
        let mut app = start_fixed_with_probe(
            locale,
            new_present_script(),
            arc_observe(observe.clone()),
            960.0,
        )?;
        open_check(&mut app)?;
        wait_id(
            &mut app,
            &status(NEW_ID),
            &res,
            MessageId::DataLocationStatusPresentUnverified,
        )?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            copy(
                &res,
                MessageId::DataLocationSummaryNewLocationNeedsVerification
            )
        );
        wait_id(
            &mut app,
            "id:observe-existing-root",
            &res,
            MessageId::StartupObserveExistingEntry,
        )?;
        app.press("id:observe-existing-root")?;
        wait_id(
            &mut app,
            "id:observe-root-title",
            &res,
            MessageId::StartupObserveTitle,
        )?;
        wait_id(
            &mut app,
            "id:observe-root-running-message",
            &res,
            MessageId::StartupObserveRunningMessage,
        )?;
        button_id(
            &app,
            "id:observe-root-running-close",
            &res,
            MessageId::Close,
        )?;
        for hidden in [
            "id:observe-root-retry",
            "id:observe-root-close",
            "id:data-location-close",
            "id:data-location-cancel",
            "id:data-location-retry",
        ] {
            assert!(!app.screen().matches(hidden)?, "{locale}: {hidden}");
        }
        assert_eq!(observe.calls(), 1);
        assert!(gate.wait_entered(Duration::from_secs(5)));
        gate.release();
        wait_id(
            &mut app,
            "id:observe-root-result-kind",
            &res,
            MessageId::StartupKindUncertain,
        )?;
        assert!(
            view_text(&app, "id:observe-root-result-message")
                .contains("could not be observed as an empty root record structure")
        );
        wait_id(
            &mut app,
            "id:observe-root-boundary",
            &res,
            MessageId::StartupObserveBoundary,
        )?;
        button_id(
            &app,
            "id:observe-root-retry",
            &res,
            MessageId::DataLocationRetry,
        )?;
        button_id(&app, "id:observe-root-close", &res, MessageId::Close)?;
        app.press("id:observe-root-close")?;
        app.wait_for("id:page-home")?;
    }
    Ok(())
}

#[test]
fn constructible_observation_outcome_kinds_localize_in_all_six_locales() -> Result<(), String> {
    let cases = [
        (
            ObserveReply::Observed,
            MessageId::StartupKindObserved,
            "Empty folder record structure observed",
        ),
        (
            ObserveReply::Indeterminate,
            MessageId::StartupKindUncertain,
            "could not be observed",
        ),
        (
            ObserveReply::Panic,
            MessageId::StartupKindFailed,
            "Read-only observation worker failed unexpectedly",
        ),
    ];
    for locale in LOCALES {
        let res = resolved(locale);
        for (reply, kind, message_part) in cases {
            let (mut app, port) = open_observe_outcome(locale, reply, 960.0)?;
            wait_id(&mut app, "id:observe-root-result-kind", &res, kind)?;
            let message = view_text(&app, "id:observe-root-result-message");
            assert!(message.contains(message_part), "{locale} {message}");
            wait_id(
                &mut app,
                "id:observe-root-boundary",
                &res,
                MessageId::StartupObserveBoundary,
            )?;
            button_id(
                &app,
                "id:observe-root-retry",
                &res,
                MessageId::DataLocationRetry,
            )?;
            button_id(&app, "id:observe-root-close", &res, MessageId::Close)?;
            assert_eq!(port.calls(), 1);
            app.press("id:observe-root-close")?;
            app.wait_for("id:page-home")?;
        }
    }
    Ok(())
}

#[test]
fn live_switch_updates_blocked_observation_running_and_outcome_without_state_change()
-> Result<(), String> {
    let (en, ja, zh) = (resolved("en"), resolved("ja"), resolved("zh-CN"));
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let observe = GatedObservePort::new(gate.clone(), ObserveReply::Indeterminate);
    let mut script = new_present_script();
    script.extend(new_present_script());
    let mut app = start_mutable(tag.clone(), calls, script, arc_observe(observe.clone()))?;
    open_check(&mut app)?;
    wait_id(
        &mut app,
        "id:observe-existing-root",
        &en,
        MessageId::StartupObserveExistingEntry,
    )?;
    app.press("id:observe-existing-root")?;
    wait_id(
        &mut app,
        "id:observe-root-title",
        &en,
        MessageId::StartupObserveTitle,
    )?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_eq!(observe.calls(), 1);
    switch_to(&tag, &mut app, "ja")?;
    wait_id(
        &mut app,
        "id:observe-root-running-message",
        &ja,
        MessageId::StartupObserveRunningMessage,
    )?;
    button_id(&app, "id:observe-root-running-close", &ja, MessageId::Close)?;
    assert_eq!(observe.calls(), 1);
    gate.release();
    wait_id(
        &mut app,
        "id:observe-root-result-kind",
        &ja,
        MessageId::StartupKindUncertain,
    )?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_id(
        &mut app,
        "id:observe-root-result-kind",
        &zh,
        MessageId::StartupKindUncertain,
    )?;
    wait_id(
        &mut app,
        "id:observe-root-boundary",
        &zh,
        MessageId::StartupObserveBoundary,
    )?;
    assert!(view_text(&app, "id:observe-root-result-message").contains("could not be observed"));
    app.press("id:observe-root-retry")?;
    wait_present_local(&mut app, "id:data-location-panel")?;
    Ok(())
}

#[test]
fn observation_running_close_keeps_the_original_close_callback() -> Result<(), String> {
    let gate = CallGate::new();
    let observe = GatedObservePort::new(gate.clone(), ObserveReply::Indeterminate);
    let mut app = start_fixed_with_probe(
        "ja",
        new_present_script(),
        arc_observe(observe.clone()),
        960.0,
    )?;
    open_check(&mut app)?;
    wait_present_local(&mut app, "id:observe-existing-root")?;
    app.press("id:observe-existing-root")?;
    wait_present_local(&mut app, "id:observe-root-running-close")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:observe-root-running-close")?;
    gate.release();
    app.wait_for("id:page-home")?;
    assert_eq!(observe.calls(), 1);
    Ok(())
}
