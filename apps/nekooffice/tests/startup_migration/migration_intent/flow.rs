use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::escape_inventory_display;
use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MigrationIntentOutcome, MigrationIntentRecord,
};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;

#[test]
fn confirm_surface_copy_cancel_close_and_reopen_behavior() -> Result<(), String> {
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    assert_eq!(view_text(&app, CONFIRM_TITLE), CONFIRM_TITLE_TEXT);
    assert_eq!(view_text(&app, CONFIRM_NOTE), CONFIRM_NOTE_TEXT);
    assert_eq!(view_text(&app, SOURCE_LABEL), SOURCE_LABEL_TEXT);
    assert_eq!(
        view_text(&app, SOURCE),
        "/tmp/nko129-app-xdg/dev.nekowite.app"
    );
    assert_eq!(view_text(&app, TARGET_LABEL), TARGET_LABEL_TEXT);
    assert_eq!(view_text(&app, TARGET), "/tmp/nko129-app-xdg/nekooffice");
    assert_eq!(view_text(&app, MARKER_LABEL), MARKER_LABEL_TEXT);
    assert_eq!(
        view_text(&app, MARKER),
        "/tmp/nko129-app-xdg/nekooffice.migration"
    );
    assert_eq!(view_text(&app, IMPACT), IMPACT_TEXT);
    assert!(app.screen().matches(CONFIRM_BUTTON)?);
    assert!(app.screen().matches(CONFIRM_CANCEL)?);
    assert!(app.screen().matches(CONFIRM_CLOSE)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    assert_eq!(probe.calls(), 3);

    app.press(CONFIRM_CANCEL)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    wait_present(&mut app, INTENT_ACTION)?;
    assert_eq!(view_text(&app, SUMMARY), LEGACY_MIGRATION_SUMMARY);
    assert_eq!(probe.calls(), 3, "Confirm Cancel keeps the snapshot");
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);

    app.press(INTENT_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);

    open_intent_ready(&mut app)?;
    assert_eq!(
        probe.calls(),
        6,
        "Confirm Close clears the snapshot so reopening runs a fresh check"
    );
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn record_intent_writes_once_with_exact_bytes_and_worker_thread_boundary() -> Result<(), String> {
    let fixture = Fixture::new("recorded");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let caller_thread = std::thread::current().id();
    let mut app = start_headless(props_with_marker(plan.clone(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    assert!(app.screen().matches(RECHECK)?);
    assert!(app.screen().matches(OUTCOME_CLOSE)?);
    assert!(!app.screen().matches("id:migration-intent-retry")?);
    assert_eq!(MigrationIntentOutcome::Recorded.title(), RECORDED_TITLE);
    assert!(MigrationIntentOutcome::Recorded.is_recorded());

    let expected = encode_marker_record(&plan, 1, 2);
    let on_disk = fs::read(marker_path(&base)).expect("marker written");
    assert_eq!(on_disk, expected);
    assert_eq!(&on_disk[..8], b"NKOMARK\0");
    let record = MigrationIntentRecord::decode(&on_disk).expect("decode marker record");
    let mut source = base.as_os_str().as_bytes().to_vec();
    source.extend_from_slice(b"/dev.nekowite.app");
    let mut target = base.as_os_str().as_bytes().to_vec();
    target.extend_from_slice(b"/nekooffice");
    assert_eq!(record.source(), source.as_slice());
    assert_eq!(record.target(), target.as_slice());
    assert_eq!(
        record.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    );

    let mut names: Vec<_> = fs::read_dir(&base)
        .expect("read base")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![std::ffi::OsString::from(marker_leaf())],
        "only the marker is created; no source/target folders"
    );
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);
    assert_eq!(
        port.bind_bases(),
        vec![base.as_os_str().as_bytes().to_vec()]
    );
    assert_eq!(
        port.inspect_bases(),
        vec![base.as_os_str().as_bytes().to_vec()]
    );
    assert_ne!(
        port.bind_threads()[0],
        caller_thread,
        "bind runs off UI thread"
    );
    assert_ne!(
        port.inspect_threads()[0],
        caller_thread,
        "inspect runs off UI thread"
    );
    assert_eq!(probe.calls(), 3, "recording never reruns the check");
    assert!(
        !app.screen().matches("id:page-home")?,
        "outcome stays in the shared panel"
    );
    Ok(())
}

#[test]
fn confirm_displays_escaped_paths_while_record_keeps_raw_bytes() -> Result<(), String> {
    let fixture = Fixture::new("escaped");
    let raw_component = b"raw-\xFF-\n-\xE2\x80\xAE";
    let base = fixture.raw_base(raw_component);
    let base_bytes = base.as_os_str().as_bytes().to_vec();
    let plan = plan_for_raw_base(&base_bytes);
    let mut source_raw = base_bytes.clone();
    source_raw.extend_from_slice(b"/dev.nekowite.app");
    let mut target_raw = base_bytes.clone();
    target_raw.extend_from_slice(b"/nekooffice");
    let mut marker_raw = base_bytes.clone();
    marker_raw.extend_from_slice(b"/nekooffice.migration");
    let source_display = escape_inventory_display(OsStr::from_bytes(&source_raw));
    let target_display = escape_inventory_display(OsStr::from_bytes(&target_raw));
    let marker_display = escape_inventory_display(OsStr::from_bytes(&marker_raw));
    assert!(source_display.contains("\\xFF"));
    assert!(source_display.contains("\\x0A"));
    assert!(source_display.contains("\\u{202E}"));

    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let mut app = start_headless(props_with_marker(plan.clone(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    assert_eq!(view_text(&app, SOURCE), source_display);
    assert_eq!(view_text(&app, TARGET), target_display);
    assert_eq!(view_text(&app, MARKER), marker_display);
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    let on_disk = fs::read(marker_path(&base)).expect("raw marker written");
    assert_eq!(on_disk, encode_marker_record(&plan, 1, 2));
    let record = MigrationIntentRecord::decode(&on_disk).expect("decode raw record");
    assert_eq!(record.source(), source_raw.as_slice());
    assert_eq!(record.target(), target_raw.as_slice());
    assert_eq!(port.bind_bases(), vec![base_bytes.clone()]);
    assert_eq!(port.inspect_bases(), vec![base_bytes]);
    Ok(())
}

#[test]
fn recorded_outcome_recheck_runs_check_marker_present_without_inspect() -> Result<(), String> {
    let fixture = Fixture::new("recheck");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    assert_eq!(port.inspect_count(), 1);
    app.press(RECHECK)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(
        port.inspect_count(),
        1,
        "Check probes marker existence only and never calls inspect"
    );
    Ok(())
}

#[test]
fn ticket_overflow_fails_closed_zero_port_and_returns_lease() -> Result<(), String> {
    let fixture = Fixture::new("ticket-max");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let props = props_with_intent_seed(plan, &probe, u64::MAX, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        MigrationIntentOutcome::TicketExhausted.message(),
    )?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    assert_marker_absent(&base);
    assert_eq!(probe.calls(), 3);
    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert_eq!(
        port.bind_count(),
        0,
        "fresh check still zero intent port calls"
    );
    assert_eq!(probe.calls(), 6);
    Ok(())
}

#[test]
fn ticket_overflow_after_one_success_keeps_marker_unchanged() -> Result<(), String> {
    let fixture = Fixture::new("ticket-max-minus-one");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let props = props_with_intent_seed(plan.clone(), &probe, u64::MAX - 1, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    let recorded_bytes = fs::read(marker_path(&base)).expect("marker written");
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);
    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        MigrationIntentOutcome::TicketExhausted.message(),
    )?;
    assert_eq!(port.bind_count(), 1, "ticket overflow makes no port call");
    assert_eq!(port.inspect_count(), 1);
    assert_eq!(
        fs::read(marker_path(&base)).expect("marker unchanged"),
        recorded_bytes
    );
    Ok(())
}

#[test]
fn epoch_exhausted_at_record_fails_closed_zero_port_and_blocks_recheck() -> Result<(), String> {
    let fixture = Fixture::new("epoch-max");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let props = props_with_generation(plan, &probe, u64::MAX - 1, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        MigrationIntentOutcome::EpochExhausted.message(),
    )?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    assert_marker_absent(&base);
    assert_eq!(probe.calls(), 3);

    app.press(RECHECK)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_eq!(probe.calls(), 3, "epoch overflow never launches a probe");
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn outcome_close_clears_state_and_navigation_keeps_note_and_home_working() -> Result<(), String> {
    let fixture = Fixture::new("outcome-close");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    assert!(app.screen().matches("id:check-data-locations")?);
    open_intent_ready(&mut app)?;
    assert_eq!(probe.calls(), 6, "reopening runs a fresh check");
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}
