use super::*;

#[test]
fn confirm_copy_is_localized_in_all_six_locales() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(CreateReply::Indeterminate)]);
        let (mut app, probe) =
            start_fixed_with_probe_handle(locale, arc_port(port.clone()), 960.0)?;
        open_check(&mut app)?;
        wait_id(
            &mut app,
            &status(NEW_ID),
            &res,
            MessageId::DataLocationStatusAbsent,
        )?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            copy(&res, MessageId::DataLocationSummaryCheckedTargetsAbsent)
        );
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            "/tmp/nko129-app-xdg/nekooffice"
        );
        wait_id(
            &mut app,
            "id:create-empty-root",
            &res,
            MessageId::StartupCreateEmptyEntry,
        )?;
        app.press("id:create-empty-root")?;
        wait_present_local(&mut app, "id:create-root-confirm-panel")?;
        for (selector, id) in [
            (
                "id:create-root-confirm-title",
                MessageId::StartupCreateTitle,
            ),
            ("id:create-root-confirm-note", MessageId::StartupCreateNote),
            (
                "id:create-root-confirm-impact",
                MessageId::StartupCreateImpact,
            ),
            (
                "id:create-root-confirm-boundary",
                MessageId::StartupCreateBoundary,
            ),
        ] {
            wait_id(&mut app, selector, &res, id)?;
        }
        assert!(
            has_plain_text(&app, &copy(&res, MessageId::StartupCreateSingleTarget)),
            "{locale}"
        );
        assert_eq!(
            view_text(&app, "id:create-root-confirm-target"),
            "/tmp/nko129-app-xdg/nekooffice"
        );
        for row in ROW_IDS {
            wait_id(
                &mut app,
                &status(row),
                &res,
                MessageId::DataLocationStatusAbsent,
            )?;
        }
        assert_localized_row_labels(&app, &res)?;
        assert_confirmation_paths(&app)?;
        for (selector, id) in [
            ("id:create-root-confirm", MessageId::StartupConfirm),
            (
                "id:create-root-confirm-cancel",
                MessageId::DataLocationCancel,
            ),
            ("id:data-location-retry", MessageId::StartupRetryCheck),
            ("id:data-location-close", MessageId::Close),
            ("id:data-location-cancel", MessageId::StartupCancelCheck),
        ] {
            button_id(&app, selector, &res, id)?;
        }
        assert_eq!(port.creates(), 0);
        app.press("id:create-root-confirm-cancel")?;
        wait_present_local(&mut app, "id:create-empty-root")?;
        assert_eq!(port.creates(), 0, "{locale}: cancel must not create");
        assert_eq!(
            probe.calls(),
            3,
            "{locale}: cancel must not rerun the probe"
        );
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            copy(&res, MessageId::DataLocationSummaryCheckedTargetsAbsent)
        );
    }
    Ok(())
}

#[test]
fn constructible_creation_outcome_kinds_localize_in_all_six_locales() -> Result<(), String> {
    let cases = [
        (
            CreateReply::Success,
            MessageId::StartupKindSuccess,
            "Empty folder structure observed",
        ),
        (
            CreateReply::Refused,
            MessageId::StartupKindNoChange,
            "Nothing was created",
        ),
        (
            CreateReply::AlreadyPresent,
            MessageId::StartupKindAlreadyPresent,
            "The target folder already exists",
        ),
        (
            CreateReply::MayHaveChanged,
            MessageId::StartupKindMayHaveChanged,
            "Creation may have left partial entries",
        ),
        (
            CreateReply::Indeterminate,
            MessageId::StartupKindUncertain,
            "The result of creation is unknown",
        ),
        (
            CreateReply::Panic,
            MessageId::StartupKindFailed,
            "Creation worker failed unexpectedly",
        ),
    ];
    for locale in LOCALES {
        let res = resolved(locale);
        for (reply, kind, message_part) in cases {
            let (mut app, port) = open_create_outcome(locale, reply, 960.0)?;
            wait_id(&mut app, "id:create-root-result-kind", &res, kind)?;
            let message = view_text(&app, "id:create-root-result-message");
            assert!(message.contains(message_part), "{locale} {message}");
            wait_id(
                &mut app,
                "id:create-root-result-boundary",
                &res,
                MessageId::StartupCreateResultBoundary,
            )?;
            if matches!(reply, CreateReply::Success) {
                assert!(!app.screen().matches("id:create-root-retry")?);
            } else {
                button_id(
                    &app,
                    "id:create-root-retry",
                    &res,
                    MessageId::DataLocationRetry,
                )?;
            }
            button_id(&app, "id:create-root-close", &res, MessageId::Close)?;
            assert_eq!(port.creates(), 1);
            app.press("id:create-root-close")?;
            app.wait_for("id:page-home")?;
        }
    }
    Ok(())
}

// Stale and Busy are app-side stamp/lease gates before port dispatch; the
// FreshRootPort API cannot return them. Their StartupKind ids are covered by
// root_creation_result unit mapping and localization contract rows.
#[test]
fn rejected_creation_outcome_kind_localizes_headless() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(CreateReply::Success)]);
        let mut app = start_fixed_at_generation(
            locale,
            all_script(),
            arc_port(port.clone()),
            960.0,
            u64::MAX - 1,
        )?;
        open_check(&mut app)?;
        wait_present_local(&mut app, "id:create-empty-root")?;
        app.press("id:create-empty-root")?;
        wait_present_local(&mut app, "id:create-root-confirm")?;
        app.press("id:create-root-confirm")?;
        wait_id(
            &mut app,
            "id:create-root-result-kind",
            &res,
            MessageId::StartupKindRejected,
        )?;
        assert!(
            view_text(&app, "id:create-root-result-message").contains("epoch overflow"),
            "{locale}"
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
        assert_eq!(port.creates(), 0, "{locale}: overflow must not create");
    }
    Ok(())
}
