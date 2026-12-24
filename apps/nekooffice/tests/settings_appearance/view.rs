use super::*;

#[test]
fn read_only_panel_freezes_theme_motion_copy_and_accessibility() -> Result<(), String> {
    let (mut app, fake) = start_without_root(false)?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;

    assert_eq!(view_text(&app, "id:settings-theme-title"), "Theme");
    assert_eq!(view_text(&app, "id:settings-theme-builtin"), "Built-in");
    assert_eq!(
        view_text(&app, "id:settings-reduced-motion-title"),
        "Reduced motion"
    );
    // Before the first read result there is loading copy, not an error warning.
    assert_eq!(
        view_text(&app, "id:settings-reduced-motion-value"),
        "Loading system motion setting…"
    );
    assert!(!present(&app, "id:settings-motion-warning")?);
    assert!(app.screen().matches("role:radiogroup[Theme]")?);
    let builtin = app
        .screen()
        .accessibility(Some("id:settings-theme-builtin"))?
        .expect("builtin radio");
    assert_eq!(builtin.role, Some(nsh_core::AccessibilityRole::Radio));
    assert_eq!(builtin.name, "Built-in");
    assert_eq!(builtin.checked, Some(nsh_core::Checked::True));
    assert!(builtin.disabled, "root-less theme selection is disabled");
    let theme_group = app
        .screen()
        .accessibility(Some("id:settings-theme-group"))?
        .expect("theme group");
    assert_eq!(theme_group.name, "Theme");
    let motion = app
        .screen()
        .accessibility(Some("id:settings-reduced-motion-value"))?
        .expect("read-only value");
    assert_ne!(motion.role, Some(nsh_core::AccessibilityRole::Radio));
    assert_ne!(motion.role, Some(nsh_core::AccessibilityRole::Button));
    assert_eq!(
        view_text(&app, "id:settings-read-only-scope"),
        "Settings are read-only; the built-in appearance with system motion rules is used for this session."
    );
    assert_eq!(
        view_text(&app, "id:settings-save-status"),
        "Authorize a data folder to change and save appearance settings. Settings are disabled."
    );

    assert!(fake.complete_next(Observed::Unknown, Observed::Unknown));
    wait_for_text(
        &mut app,
        "id:settings-reduced-motion-value",
        "On — system setting unavailable",
    )?;
    assert_eq!(
        view_text(&app, "id:settings-motion-warning"),
        "System reduced-motion setting could not be read; motion is disabled."
    );
    assert_eq!(
        view_text(&app, "id:settings-system-color-warning"),
        "System color scheme is unavailable. Using Light for this session."
    );
    // Warnings remain visible in read-only state.
    assert!(present(&app, "id:settings-motion-warning")?);
    assert!(present(&app, "id:settings-system-color-warning")?);
    for selector in [
        "id:settings-panel",
        "id:settings-title",
        "id:settings-theme-title",
        "id:settings-theme-group",
        "id:settings-theme-builtin",
        "id:settings-color-scheme-title",
        "id:settings-reduced-motion-title",
        "id:settings-reduced-motion-value",
        "id:settings-motion-warning",
        "id:settings-system-color-warning",
        "id:settings-read-only-scope",
        "id:settings-close",
    ] {
        super::support::assert_visible_layout(&app, selector)?;
    }
    Ok(())
}

#[test]
fn missing_watch_shows_subscription_warning_and_retries_on_foreground() -> Result<(), String> {
    let (mut app, immediate) = start_with_immediate(
        true,
        Observed::Known(SystemColor::Light),
        Observed::Known(SystemMotion::Reduce),
    )?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_for_text(
        &mut app,
        "id:settings-subscription-warning",
        "System changes may not update until this window is focused again.",
    )?;
    assert_eq!(immediate.watch_calls(), 1);
    assert_eq!(immediate.read_request_count(), 1);

    // A foreground transition retries the failed watch and re-reads both sources.
    immediate.set_watch_fail(false);
    immediate.push(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::NoPreference),
    );
    app.set_environment("appearance.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("appearance.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_for_text(&mut app, "id:settings-reduced-motion-value", "Off (system)")?;
    assert_eq!(immediate.watch_calls(), 2);
    assert_eq!(immediate.read_request_count(), 2);
    assert!(!present(&app, "id:settings-subscription-warning")?);
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0x171714ff)
    );
    Ok(())
}

#[test]
fn async_subscription_status_sets_and_clears_warning() -> Result<(), String> {
    let (mut app, fake) = start_without_root(false)?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    assert!(fake.complete_next(
        Observed::Known(SystemColor::Light),
        Observed::Known(SystemMotion::Reduce)
    ));
    pump(&mut app, Duration::from_millis(40))?;
    assert!(!present(&app, "id:settings-subscription-warning")?);

    fake.push_subscription_status(SubscriptionStatus::Unavailable);
    wait_for_text(
        &mut app,
        "id:settings-subscription-warning",
        "System changes may not update until this window is focused again.",
    )?;

    // A later active status from the same asynchronous watch clears the warning.
    fake.push_subscription_status(SubscriptionStatus::Active);
    pump(&mut app, Duration::from_millis(40))?;
    assert!(!present(&app, "id:settings-subscription-warning")?);

    // Foreground replaces the watch; the replacement reports an asynchronous
    // failure, which can later recover to Active and clear the warning.
    fake.push_subscription_status(SubscriptionStatus::Unavailable);
    wait_for_text(
        &mut app,
        "id:settings-subscription-warning",
        "System changes may not update until this window is focused again.",
    )?;
    fake.prepare_subscription_status(SubscriptionStatus::Active);
    app.set_environment("appearance.subscription.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("appearance.subscription.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    pump(&mut app, Duration::from_millis(40))?;
    assert!(!present(&app, "id:settings-subscription-warning")?);
    Ok(())
}
