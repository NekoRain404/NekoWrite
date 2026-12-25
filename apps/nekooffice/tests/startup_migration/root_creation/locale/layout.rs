use super::*;

fn assert_fit(app: &Headless, panel: &str, buttons: &[&str], width: f32) -> Result<(), String> {
    let check = |selector: &str| -> Result<(), String> {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        assert!(!layout.hidden && !layout.clipped, "{selector}");
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0,
            "{selector}: {b:?}"
        );
        assert!(b.origin.x.0 + b.size.width.0 <= width, "{selector}: {b:?}");
        assert!(b.origin.y.0 + b.size.height.0 <= 640.0, "{selector}: {b:?}");
        Ok(())
    };
    check(panel)?;
    let mut previous: Option<(f32, f32)> = None;
    for selector in buttons {
        check(selector)?;
        let origin = app
            .screen()
            .layout(selector)?
            .expect("layout")
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(prev) = previous {
            let same_row = (prev.1 - now.1).abs() < 0.5;
            assert!(
                if same_row {
                    now.0 > prev.0
                } else {
                    now.1 > prev.1
                },
                "{selector} out of order"
            );
        }
        previous = Some(now);
    }
    Ok(())
}

fn assert_horizontal_fit(app: &Headless, selectors: &[&str], width: f32) -> Result<(), String> {
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= width,
            "{selector}: {b:?}"
        );
    }
    Ok(())
}

#[test]
fn es_ja_420px_confirm_running_observation_and_long_failure_fit() -> Result<(), String> {
    for locale in ["ja", "es"] {
        let res = resolved(locale);
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(CreateReply::Indeterminate)]);
        let mut app = start_fixed(locale, arc_port(port), 420.0)?;
        open_check(&mut app)?;
        wait_present_local(&mut app, "id:create-empty-root")?;
        app.press("id:create-empty-root")?;
        wait_present_local(&mut app, "id:create-root-confirm-title")?;
        assert_fit(&app, "id:create-root-confirm-panel", &CREATE_BUTTONS, 420.0)?;
        assert_horizontal_fit(
            &app,
            &[
                "id:create-root-confirm-title",
                "id:create-root-confirm-note",
                "id:create-root-confirm-target",
                "id:create-root-confirm-impact",
                "id:create-root-confirm-boundary",
            ],
            420.0,
        )?;
        assert_eq!(
            view_text(&app, "id:create-root-confirm-title"),
            copy(&res, MessageId::StartupCreateTitle)
        );

        let gate = CallGate::new();
        let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
            gate: gate.clone(),
            reply: CreateReply::Indeterminate,
        }]);
        let mut app = start_fixed(locale, arc_port(port), 420.0)?;
        open_check(&mut app)?;
        wait_present_local(&mut app, "id:create-empty-root")?;
        app.press("id:create-empty-root")?;
        wait_present_local(&mut app, "id:create-root-confirm")?;
        app.press("id:create-root-confirm")?;
        wait_present_local(&mut app, "id:create-root-running-title")?;
        assert!(gate.wait_entered(Duration::from_secs(5)));
        assert_fit(
            &app,
            "id:create-root-running-panel",
            &RUNNING_BUTTONS,
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:create-root-running-title",
                "id:create-root-running-message",
            ],
            420.0,
        )?;
        gate.release();

        let (app, _port) = open_observe_outcome(locale, ObserveReply::Indeterminate, 420.0)?;
        assert_fit(
            &app,
            "id:observe-root-panel",
            &["id:observe-root-retry", "id:observe-root-close"],
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:observe-root-title",
                "id:observe-root-result-kind",
                "id:observe-root-result-message",
                "id:observe-root-boundary",
            ],
            420.0,
        )?;
        assert_eq!(
            view_text(&app, "id:observe-root-result-kind"),
            copy(&res, MessageId::StartupKindUncertain)
        );

        let (mut app, _port) = open_create_outcome(locale, CreateReply::Panic, 420.0)?;
        wait_id(
            &mut app,
            "id:create-root-result-kind",
            &res,
            MessageId::StartupKindFailed,
        )?;
        assert_fit(
            &app,
            "id:create-root-result-panel",
            &["id:create-root-retry", "id:create-root-close"],
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:create-root-result-kind",
                "id:create-root-result-message",
                "id:create-root-result-boundary",
            ],
            420.0,
        )?;
        let message = view_text(&app, "id:create-root-result-message");
        assert!(
            message.contains("Creation worker failed unexpectedly"),
            "{message}"
        );
        assert!(
            message.len() > 100,
            "expected a long worker failure message: {message}"
        );
    }
    Ok(())
}
