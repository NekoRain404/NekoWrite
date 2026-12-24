use super::*;

#[test]
fn stale_and_cancelled_read_never_publishes_then_latest_publishes_once() -> Result<(), String> {
    let (mut app, fake) = start_without_root(false)?;
    assert_eq!(fake.read_request_count(), 1);
    let first_request = fake.pending_requests()[0];

    // A system hint while a read is in flight invalidates it and queues one
    // latest request without issuing another concurrent port read.
    assert!(fake.emit_change());
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 1);
    assert_eq!(fake.cancellation_seen(first_request), Some(true));

    // Completing the cancelled read must not publish its colors.
    assert!(fake.complete_next(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::NoPreference)
    ));
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 2);
    let second = fake.pending_requests();
    assert_eq!(second.len(), 1);
    assert!(second[0] > first_request);
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0xfbfaf6ff),
        "stale dark result must not change the window"
    );

    // The re-issued latest request is accepted and updates the immutable signal.
    assert!(fake.complete_next(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::Reduce)
    ));
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.pending_requests().len(), 0);
    // Root is unavailable, yet OS reads continue independently of settings.
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0x171714ff)
    );
    Ok(())
}

#[test]
fn failed_read_disables_motion_and_is_not_automatically_retried() -> Result<(), String> {
    let (mut app, fake) = start_without_root(false)?;
    assert!(fake.complete_next(Observed::Unknown, Observed::Unknown));
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 1);
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_for_text(
        &mut app,
        "id:settings-reduced-motion-value",
        "On — system setting unavailable",
    )?;
    assert_eq!(
        view_text(&app, "id:settings-motion-warning"),
        "System reduced-motion setting could not be read; motion is disabled."
    );
    // Failure is terminal until an explicit change/foreground read; no retry loop.
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 1);
    Ok(())
}

#[test]
fn foreground_transition_invalidates_inflight_read_and_coalesces_latest() -> Result<(), String> {
    let (mut app, fake) = start_without_root(false)?;
    let first = fake.pending_requests()[0];
    app.set_environment("appearance.foreground.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("appearance.foreground.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 1);
    assert_eq!(fake.cancellation_seen(first), Some(true));
    assert!(fake.complete_next(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::NoPreference)
    ));
    pump(&mut app, Duration::from_millis(40))?;
    assert_eq!(fake.read_request_count(), 2);
    let pending = fake.pending_requests();
    assert_eq!(pending.len(), 1);
    assert!(pending[0] > first);
    // The stale foreground-invalidated result did not change the window.
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0xfbfaf6ff)
    );
    Ok(())
}
