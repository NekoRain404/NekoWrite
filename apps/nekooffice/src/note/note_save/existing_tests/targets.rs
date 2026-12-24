use super::outcomes::*;
use super::*;

fn probe_app(probe: fn() -> nsh_core::element::Root, selector: &str) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(probe())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for(selector)?;
    Ok(app)
}

#[test]
fn stale_target_id_or_baseline_fails_closed_without_success_or_lock() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundStaleTargetProbe>, "id:stale-target-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-target-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true|true|true|true");
    let app = probe_app(
        Root::of::<BoundStaleBaselineProbe>,
        "id:stale-baseline-probe",
    )?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-baseline-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true|true|true|true");
    Ok(())
}

#[test]
fn stale_ticket_ignored_while_checking_and_after_completion() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundStaleTicketProbe>, "id:stale-ticket-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-ticket-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true");
    Ok(())
}

#[test]
fn owner_mismatch_fails_before_ticket_and_capture_debug_redacts_body() -> Result<(), String> {
    let app = probe_app(Root::of::<OwnerMismatchProbe>, "id:owner-mismatch-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:owner-mismatch-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true");
    Ok(())
}

#[test]
fn oversized_bound_capture_and_begin_fail_before_ticket() -> Result<(), String> {
    let app = probe_app(Root::of::<OversizedBoundProbe>, "id:oversized-bound-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:oversized-bound-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true");
    Ok(())
}

#[test]
fn unknown_late_callbacks_do_not_unlock_or_reapply() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundUnknownLateProbe>, "id:unknown-late-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:unknown-late-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true");
    Ok(())
}
