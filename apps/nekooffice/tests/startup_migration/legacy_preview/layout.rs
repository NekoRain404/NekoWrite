use super::super::*;
use super::support::*;
use super::wait_present;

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
fn preview_running_and_result_controls_stay_reachable_in_960x640() -> Result<(), String> {
    let long_base = format!("/tmp/nko129-{}", "segment-".repeat(40));
    let plan = plan_with_base(long_base.as_bytes());
    let entries: Vec<_> = (0..32)
        .map(|index| {
            let name = format!("entry-{index:02}-{}", "x".repeat(88));
            regular(name.as_bytes(), index as u64)
        })
        .collect();
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Blocked {
        gate: gate.clone(),
        reply: Reply::Listing(listing(
            entries,
            Some(nekooffice_migration::RootInventoryTruncation::EntryLimit),
        )),
    }]);
    let mut app = start_headless(props_with_port(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    assert_reachable(&app, PREVIEW_PANEL)?;
    assert_reachable(&app, PREVIEW_CLOSE)?;
    gate.release();
    wait_text(
        &mut app,
        PREVIEW_COUNT,
        "Top-level entries listed: 32 (truncated; more entries may exist)",
    )?;
    for selector in [PREVIEW_RETRY, PREVIEW_CANCEL, PREVIEW_CLOSE] {
        assert_reachable(&app, selector)?;
    }
    Ok(())
}
