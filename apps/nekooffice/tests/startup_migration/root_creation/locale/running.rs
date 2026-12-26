use super::*;

#[test]
fn blocked_create_running_copy_and_cancel_requested_localize_in_all_six_locales()
-> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let gate = CallGate::new();
        let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
            gate: gate.clone(),
            reply: CreateReply::Indeterminate,
        }]);
        let mut app = start_fixed(locale, arc_port(port.clone()), 960.0)?;
        open_check(&mut app)?;
        wait_present_local(&mut app, "id:create-empty-root")?;
        app.press("id:create-empty-root")?;
        wait_present_local(&mut app, "id:create-root-confirm")?;
        app.press("id:create-root-confirm")?;
        wait_id(
            &mut app,
            "id:create-root-running-title",
            &res,
            MessageId::StartupCreateRunningTitle,
        )?;
        wait_id(
            &mut app,
            "id:create-root-running-message",
            &res,
            MessageId::StartupCreateRunningMessage,
        )?;
        for (selector, id) in [
            (
                "id:create-root-running-cancel",
                MessageId::DataLocationCancel,
            ),
            ("id:create-root-running-close", MessageId::Close),
            ("id:data-location-retry", MessageId::StartupRetryCheck),
            ("id:data-location-cancel", MessageId::StartupCancelCheck),
        ] {
            button_id(&app, selector, &res, id)?;
        }
        assert_eq!(port.creates(), 1);
        assert!(gate.wait_entered(Duration::from_secs(5)));
        app.press("id:create-root-running-cancel")?;
        wait_id(
            &mut app,
            "id:create-root-running-message",
            &res,
            MessageId::StartupCreateCancelRequested,
        )?;
        assert_eq!(
            view_text(&app, "id:create-root-running-title"),
            copy(&res, MessageId::StartupCreateRunningTitle)
        );
        gate.release();
        wait_id(
            &mut app,
            "id:create-root-result-kind",
            &res,
            MessageId::StartupKindUncertain,
        )?;
        assert!(
            view_text(&app, "id:create-root-result-message")
                .contains("The result of creation is unknown")
        );
        wait_id(
            &mut app,
            "id:create-root-result-boundary",
            &res,
            MessageId::StartupCreateResultBoundary,
        )?;
        button_id(
            &app,
            "id:create-root-retry",
            &res,
            MessageId::DataLocationRetry,
        )?;
        button_id(&app, "id:create-root-close", &res, MessageId::Close)?;
    }
    Ok(())
}

#[test]
fn live_switch_updates_confirm_and_blocked_create_without_state_change() -> Result<(), String> {
    let (en, ja, zh) = (resolved("en"), resolved("ja"), resolved("zh-CN"));
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: CreateReply::Indeterminate,
    }]);
    let (mut app, probe) = start_mutable_with_probe(
        tag.clone(),
        calls.clone(),
        all_script(),
        arc_port(port.clone()),
    )?;
    open_check(&mut app)?;
    wait_id(
        &mut app,
        "id:create-empty-root",
        &en,
        MessageId::StartupCreateEmptyEntry,
    )?;
    app.press("id:create-empty-root")?;
    wait_id(
        &mut app,
        "id:create-root-confirm-title",
        &en,
        MessageId::StartupCreateTitle,
    )?;
    assert_localized_row_labels(&app, &en)?;
    assert_confirmation_paths(&app)?;
    wait_id(
        &mut app,
        &status(NEW_ID),
        &en,
        MessageId::DataLocationStatusAbsent,
    )?;
    assert_eq!(port.creates(), 0);
    assert_eq!(probe.calls(), 3);
    switch_to(&tag, &mut app, "ja")?;
    wait_id(
        &mut app,
        "id:create-root-confirm-title",
        &ja,
        MessageId::StartupCreateTitle,
    )?;
    wait_id(
        &mut app,
        "id:create-root-confirm-impact",
        &ja,
        MessageId::StartupCreateImpact,
    )?;
    wait_id(
        &mut app,
        &status(NEW_ID),
        &ja,
        MessageId::DataLocationStatusAbsent,
    )?;
    assert_localized_row_labels(&app, &ja)?;
    assert_confirmation_paths(&app)?;
    assert_eq!(
        view_text(&app, "id:create-root-confirm-target"),
        "/tmp/nko129-app-xdg/nekooffice"
    );
    assert_eq!(port.creates(), 0);
    assert_eq!(probe.calls(), 3, "live switch must not rerun the probe");
    button_id(
        &app,
        "id:create-root-confirm",
        &ja,
        MessageId::StartupConfirm,
    )?;
    assert_eq!(port.creates(), 0);
    app.press("id:create-root-confirm")?;
    wait_id(
        &mut app,
        "id:create-root-running-title",
        &ja,
        MessageId::StartupCreateRunningTitle,
    )?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_id(
        &mut app,
        "id:create-root-running-title",
        &zh,
        MessageId::StartupCreateRunningTitle,
    )?;
    wait_id(
        &mut app,
        "id:create-root-running-message",
        &zh,
        MessageId::StartupCreateRunningMessage,
    )?;
    assert_eq!(port.creates(), 1);
    app.press("id:create-root-running-cancel")?;
    wait_id(
        &mut app,
        "id:create-root-running-message",
        &zh,
        MessageId::StartupCreateCancelRequested,
    )?;
    assert_eq!(port.creates(), 1);
    gate.release();
    wait_id(
        &mut app,
        "id:create-root-result-kind",
        &zh,
        MessageId::StartupKindUncertain,
    )?;
    assert!(
        view_text(&app, "id:create-root-result-message")
            .contains("The result of creation is unknown")
    );
    assert!(calls.load(Ordering::SeqCst) >= 2);
    Ok(())
}
