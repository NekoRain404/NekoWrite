use super::super::*;
use super::support::*;
use super::wait_present;

use std::fs;

fn assert_reachable(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or(format!("missing layout for {selector}"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be reachable"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0,
        "{selector}: {bounds:?}"
    );
    assert!(
        bounds.origin.x.0 + bounds.size.width.0 <= 960.0,
        "{selector} inside 960 width: {bounds:?}"
    );
    assert!(
        bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} inside 640 height: {bounds:?}"
    );
    Ok(())
}

#[test]
fn confirm_running_and_outcome_controls_stay_reachable_in_960x640_with_long_paths()
-> Result<(), String> {
    let fixture = Fixture::new("layout");
    let long_component = format!("segment-{}", "x".repeat(180));
    let base = fixture.root().join(&long_component);
    fs::create_dir(&base).expect("long fixture base");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::BlockedDelegate { gate: gate.clone() }],
        vec![InspectStep::Delegate],
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    for selector in [CONFIRM_BUTTON, CONFIRM_CANCEL, CONFIRM_CLOSE] {
        assert_reachable(&app, selector)?;
    }
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    for selector in [RUNNING_CANCEL, RUNNING_CLOSE] {
        assert_reachable(&app, selector)?;
    }
    gate.release();
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    for selector in [RECHECK, OUTCOME_CLOSE] {
        assert_reachable(&app, selector)?;
    }
    Ok(())
}
