use super::super::*;
use super::support::*;
use super::{CONFIRM_IMPACT_TEXT, wait_absent, wait_present};
use std::os::unix::ffi::OsStrExt;

use nekooffice_migration::fresh_root::{
    FreshRootRefusal, MAX_ROOT_RECORD_BYTES, ROOT_RECORD_SCHEMA_VERSION, RootRecord,
};

const BASE: &str = "/tmp/nko129-app-xdg";

fn expected_refusal_message(reason: FreshRootRefusal) -> &'static str {
    match reason {
        FreshRootRefusal::BaseMissing => {
            "The data base folder does not exist. Nothing was created; missing parent folders are not created."
        }
        FreshRootRefusal::BaseNotDirectory => {
            "The data base path is not a folder. Nothing was created."
        }
        FreshRootRefusal::BasePermissionDenied => {
            "Permission to open the data base folder was denied. Nothing was created."
        }
        FreshRootRefusal::BaseUnavailable => {
            "The data base folder is unavailable. Nothing was created."
        }
        FreshRootRefusal::UnsafeBase => {
            "The data base path was rejected as unsafe. Nothing was created."
        }
        FreshRootRefusal::Unsupported => {
            "Safe folder creation is not supported on this filesystem or platform. Nothing was created."
        }
        FreshRootRefusal::GuardPresent => {
            "A target entry is already present. Nothing was created or overwritten."
        }
        FreshRootRefusal::Cancelled => {
            "Creation was cancelled before the folder was created. Nothing was changed."
        }
    }
}

#[test]
fn confirm_surface_freezes_texts_and_unmounts_check_panel() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_check_absent(&mut app)?;
    assert_eq!(view_text(&app, CREATE_BUTTON), CREATE_BUTTON_TEXT);
    app.press(CREATE_BUTTON)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    assert!(
        !app.screen().matches("id:data-location-panel")?,
        "the check panel must unmount while the confirmation surface is open"
    );
    assert_eq!(view_text(&app, CONFIRM_TITLE), CONFIRM_TITLE_TEXT);
    for (row_id, expected) in ROW_IDS.iter().zip(expected_paths(BASE)) {
        let selector = format!("id:data-location-path-{row_id}");
        assert_eq!(
            view_text(&app, &selector),
            String::from_utf8(expected).expect("UTF-8 fixture path"),
            "confirmation keeps the checked path for {row_id}"
        );
    }
    assert_eq!(
        view_text(&app, CONFIRM_TARGET),
        format!("{BASE}/nekooffice")
    );
    assert_eq!(view_text(&app, CONFIRM_IMPACT), CONFIRM_IMPACT_TEXT);
    assert!(view_text(&app, CONFIRM_IMPACT).contains("No files are opened"));
    assert!(view_text(&app, CONFIRM_IMPACT).contains("no migration runs"));
    assert!(view_text(&app, CONFIRM_IMPACT).contains("no settings"));
    assert!(
        view_text(&app, CONFIRM_IMPACT)
            .contains("no settings, documents or services are connected")
    );
    let boundary = view_text(&app, "id:create-root-confirm-boundary");
    assert!(boundary.contains("parent folders"), "{boundary}");
    assert!(
        boundary.contains("settings, database, indexes"),
        "{boundary}"
    );
    assert!(
        boundary.contains("files, migration or services"),
        "{boundary}"
    );
    assert!(app.screen().matches(CONFIRM_ACTION)?);
    assert!(app.screen().matches(CONFIRM_CANCEL)?);
    assert_eq!(
        port.create_count(),
        0,
        "entering confirmation creates nothing"
    );

    app.press(CONFIRM_CANCEL)?;
    wait_absent(&mut app, CONFIRM_PANEL)?;
    wait_present(&mut app, "id:data-location-panel")?;
    wait_present(&mut app, CREATE_BUTTON)?;
    assert_eq!(view_text(&app, SUMMARY), CHECKED_ABSENT_SUMMARY);
    assert_eq!(probe.calls(), 3);
    assert_eq!(
        port.create_count(),
        0,
        "confirmation cancel creates nothing"
    );
    Ok(())
}

#[test]
fn confirm_creates_once_with_expected_binding_request_and_success_text() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    assert_eq!(view_text(&app, RESULT_MESSAGE), SUCCESS_TEXT);
    assert!(
        !app.screen().matches("id:page-home")?,
        "creation never navigates to a formal Home or service"
    );
    assert!(!app.screen().matches(CONFIRM_ACTION)?);
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert_eq!(
        port.create_count(),
        1,
        "confirm must call create exactly once"
    );
    let create = &port.creates()[0];
    let request = &create.request;
    assert_eq!(request.base().as_bytes(), BASE.as_bytes());
    assert_eq!(request.target_leaf().as_bytes(), b"nekooffice");
    let guards = request.guard_leaves();
    assert_eq!(guards[0].as_bytes(), b"dev.nekowite.app");
    assert_eq!(guards[1].as_bytes(), b"nekooffice.migration");
    assert!(!request.record_bytes().is_empty());
    assert!(request.record_bytes().len() <= MAX_ROOT_RECORD_BYTES);
    let record = RootRecord::decode(request.record_bytes()).expect("bound record decodes");
    assert_eq!(record.schema_version(), ROOT_RECORD_SCHEMA_VERSION);
    assert_eq!(record.target_raw(), format!("{BASE}/nekooffice").as_bytes());
    assert_eq!(
        request.target_path().as_bytes(),
        format!("{BASE}/nekooffice").as_bytes()
    );
    app.settle();
    assert_eq!(port.create_count(), 1, "success must not auto-create again");
    Ok(())
}

#[test]
fn repeated_confirm_press_starts_only_one_create() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Success,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    let _ = app.press(CONFIRM_ACTION);
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.settle();
    assert_eq!(
        port.create_count(),
        1,
        "duplicate confirm must not create twice"
    );
    assert!(!app.screen().matches(CONFIRM_ACTION)?);
    gate.release();
    wait_present(&mut app, RESULT_PANEL)?;
    wait_result_kind(&mut app, "success")?;
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn confirm_keeps_raw_non_utf8_bytes_for_port_and_escapes_display() -> Result<(), String> {
    let raw_base = b"/tmp/nko129-\xff-xdg";
    let plan = plan_with_base(raw_base);
    let mut probe_paths = Vec::new();
    for leaf in [
        b"nekooffice".as_slice(),
        b"dev.nekowite.app",
        b"nekooffice.migration",
    ] {
        let mut path = raw_base.to_vec();
        path.push(b'/');
        path.extend_from_slice(leaf);
        probe_paths.push(path);
    }
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    let shown_target = view_text(&app, CONFIRM_TARGET);
    assert!(
        shown_target.to_lowercase().contains("\\xff") && shown_target.ends_with("/nekooffice"),
        "display must escape non-UTF-8 bytes: {shown_target}"
    );
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    assert_eq!(probe.call_paths(), probe_paths);
    assert_eq!(port.create_count(), 1);
    let request = &port.creates()[0].request;
    assert_eq!(request.base().as_bytes(), raw_base);
    let mut expected_target = raw_base.to_vec();
    expected_target.extend_from_slice(b"/nekooffice");
    assert_eq!(request.target_path().as_bytes(), expected_target.as_slice());
    let record = RootRecord::decode(request.record_bytes()).expect("bound record decodes");
    assert_eq!(record.target_raw(), expected_target.as_slice());
    Ok(())
}

#[test]
fn refused_no_change_reasons_map_to_finite_messages() -> Result<(), String> {
    let reasons = [
        FreshRootRefusal::BaseMissing,
        FreshRootRefusal::BaseNotDirectory,
        FreshRootRefusal::BasePermissionDenied,
        FreshRootRefusal::BaseUnavailable,
        FreshRootRefusal::UnsafeBase,
        FreshRootRefusal::Unsupported,
        FreshRootRefusal::GuardPresent,
        FreshRootRefusal::Cancelled,
    ];
    let mut messages = Vec::new();
    for reason in reasons {
        let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Refused(reason))]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_confirm(&mut app)?;
        confirm_and_wait_result(&mut app)?;
        wait_result_kind(&mut app, "no-change")?;
        let message = view_text(&app, RESULT_MESSAGE);
        assert_eq!(message, expected_refusal_message(reason), "{reason:?}");
        assert!(!app.screen().matches(CONFIRM_ACTION)?);
        assert_eq!(port.create_count(), 1);
        app.settle();
        assert_eq!(port.create_count(), 1);
        messages.push(message);
    }
    messages.sort();
    messages.dedup();
    assert_eq!(messages.len(), 8, "each refusal keeps a distinct message");
    Ok(())
}

#[test]
fn created_confirmation_validation_faults_never_report_success() -> Result<(), String> {
    let faults = [
        ObservationFault::GuardPresent,
        ObservationFault::EntriesExtra,
        ObservationFault::RecordAbsent,
        ObservationFault::RecordNotRegular,
        ObservationFault::RecordWrongTarget,
        ObservationFault::RecordInvalid,
        ObservationFault::BaseSyncUnconfirmed,
        ObservationFault::CommitUnconfirmed,
        ObservationFault::DirectoryPermissions,
        ObservationFault::DirectoryOwner,
        ObservationFault::DirectoryIdentity,
        ObservationFault::DirectoryNotDirectory,
    ];
    for fault in faults {
        let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Fault(fault))]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_confirm(&mut app)?;
        confirm_and_wait_result(&mut app)?;
        wait_result_kind(&mut app, "uncertain")?;
        let message = view_text(&app, RESULT_MESSAGE);
        assert!(
            message.contains("could not be confirmed"),
            "{fault:?}: {message}"
        );
        assert_ne!(message, SUCCESS_TEXT);
        assert_no_forbidden_success_words(&message, &format!("{fault:?}"));
        assert!(!app.screen().matches(CREATE_BUTTON)?);
        assert_eq!(port.create_count(), 1, "{fault:?}");
        app.settle();
        assert_eq!(port.create_count(), 1, "{fault:?} auto-recreate");
    }
    Ok(())
}

#[test]
fn already_present_keeps_data_and_removes_create_entry() -> Result<(), String> {
    let mut script = all_absent_script();
    script.extend([
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]);
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::AlreadyPresent)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "already-present")?;
    let message = view_text(&app, RESULT_MESSAGE);
    assert!(message.contains("already exists"), "{message}");
    assert!(message.contains("nothing was overwritten"), "{message}");
    assert_no_forbidden_success_words(&message, "already-present");
    assert_eq!(port.create_count(), 1);
    app.press(RESULT_RETRY)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert_eq!(probe.calls(), 6, "Retry only runs a read-only check");
    assert_eq!(port.create_count(), 1, "Retry must not create again");
    Ok(())
}

#[test]
fn residue_and_indeterminate_outcomes_never_report_success_or_auto_recreate() -> Result<(), String>
{
    let cases = [
        (Reply::MayHaveChanged, "may-have-changed"),
        (Reply::Indeterminate, "uncertain"),
    ];
    for (reply, kind) in cases {
        let mut script = all_absent_script();
        script.extend([
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ]);
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(reply)]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_confirm(&mut app)?;
        confirm_and_wait_result(&mut app)?;
        wait_result_kind(&mut app, kind)?;
        let message = view_text(&app, RESULT_MESSAGE);
        assert_ne!(message, SUCCESS_TEXT);
        assert_no_forbidden_success_words(&message, kind);
        assert!(!message.to_lowercase().contains("unchanged"), "{message}");
        if kind == "may-have-changed" {
            assert!(message.contains("residue"), "{message}");
        } else {
            assert!(message.contains("unknown"), "{message}");
        }
        assert!(
            message.contains("nothing was removed automatically"),
            "{message}"
        );
        assert!(!app.screen().matches(CREATE_BUTTON)?);
        assert_eq!(port.create_count(), 1);
        app.settle();
        assert_eq!(port.create_count(), 1, "{kind}: no auto-recreate");
        app.press(RESULT_RETRY)?;
        wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
        wait_status(&mut app, "nekooffice", "present-unverified")?;
        assert!(!app.screen().matches(CREATE_BUTTON)?);
        assert_eq!(probe.calls(), 6, "{kind}: Retry only re-checks");
        assert_eq!(port.create_count(), 1, "{kind}: Retry does not create");
    }
    Ok(())
}

#[test]
fn observed_path_is_readonly_and_never_upgrades_to_a_receipt() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeFreshRootPort::with_observe_script(
        Vec::new(),
        vec![ObserveStep::Immediate(ObserveReply::Success)],
    );
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    wait_present(&mut app, OBSERVE_BUTTON)?;
    app.press(OBSERVE_BUTTON)?;
    wait_present(&mut app, OBSERVE_PANEL)?;
    wait_observe_kind(&mut app, "observed")?;
    assert_eq!(view_text(&app, OBSERVE_MESSAGE), OBSERVED_TEXT);
    assert!(!OBSERVED_TEXT.to_lowercase().contains("success"));
    assert!(!OBSERVED_TEXT.to_lowercase().contains("verified"));
    assert!(app.screen().matches("id:observe-root-boundary")?);
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert!(!app.screen().matches("id:page-home")?);
    assert_eq!(port.observe_count(), 1);
    assert_eq!(port.create_count(), 0, "observation cannot create");
    let request = &port.observe_requests()[0];
    assert_eq!(request.base().as_bytes(), BASE.as_bytes());
    assert_eq!(request.target_leaf().as_bytes(), b"nekooffice");
    let guards = request.guard_leaves();
    assert_eq!(guards[0].as_bytes(), b"dev.nekowite.app");
    assert_eq!(guards[1].as_bytes(), b"nekooffice.migration");
    let record = RootRecord::decode(request.record_bytes()).expect("bound record decodes");
    assert_eq!(record.target_raw(), format!("{BASE}/nekooffice").as_bytes());
    assert!(!app.screen().matches(CONFIRM_ACTION)?);
    app.press(OBSERVE_CLOSE)?;
    app.wait_for("id:page-home")?;

    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeFreshRootPort::with_observe_script(
        Vec::new(),
        vec![ObserveStep::Immediate(ObserveReply::InvalidStructure)],
    );
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, OBSERVE_BUTTON)?;
    app.press(OBSERVE_BUTTON)?;
    wait_present(&mut app, OBSERVE_PANEL)?;
    wait_observe_kind(&mut app, "uncertain")?;
    let message = view_text(&app, OBSERVE_MESSAGE);
    assert!(message.contains("could not be observed"), "{message}");
    assert!(
        !message
            .to_lowercase()
            .contains("service permission is granted")
    );
    assert_eq!(port.create_count(), 0);
    assert_eq!(port.observe_count(), 1);
    Ok(())
}

#[test]
fn confirm_surface_fits_960x640_with_long_paths() -> Result<(), String> {
    let long_base = format!("/tmp/nko129-{}", "segment-".repeat(40));
    let plan = plan_with_base(long_base.as_bytes());
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    for selector in [CONFIRM_ACTION, CONFIRM_CANCEL, "id:data-location-retry"] {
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
            "{bounds:?}"
        );
        assert!(
            bounds.origin.x.0 + bounds.size.width.0 <= 960.0,
            "{selector} inside 960 width: {bounds:?}"
        );
        assert!(
            bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
            "{selector} inside 640 height: {bounds:?}"
        );
    }
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    let layout = app
        .screen()
        .layout(RESULT_CLOSE)?
        .ok_or("missing result close layout")?;
    assert!(!layout.hidden && !layout.clipped);
    Ok(())
}
