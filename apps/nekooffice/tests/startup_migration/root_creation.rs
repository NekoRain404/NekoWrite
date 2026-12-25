use super::*;

#[path = "root_creation/confirm.rs"]
mod confirm;
#[path = "root_creation/lifecycle.rs"]
mod lifecycle;
#[path = "root_creation/locale.rs"]
mod locale;
#[path = "root_creation/regression.rs"]
mod regression;
#[path = "root_creation/support.rs"]
mod support;

const CREATE_EMPTY_ROOT: &str = "id:create-empty-root";
const CREATE_CONFIRM_PANEL: &str = "id:create-root-confirm-panel";
const CONFIRM_TITLE: &str = "id:create-root-confirm-title";
const CONFIRM_TARGET: &str = "id:create-root-confirm-target";
const CONFIRM_IMPACT: &str = "id:create-root-confirm-impact";
const CONFIRM_CANCEL: &str = "id:create-root-confirm-cancel";
const CONFIRM_IMPACT_TEXT: &str = "This creates only the empty folder and its root record. No files are opened, no migration runs, and no settings, documents or services are connected.";

fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector}; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_absent(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if !app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} to disappear; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn all_absent_offers_create_action_and_opens_confirm_surface() -> Result<(), String> {
    let base = "/tmp/nko129-app-xdg";
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;

    wait_present(&mut app, CREATE_EMPTY_ROOT)?;
    app.press(CREATE_EMPTY_ROOT)?;
    wait_present(&mut app, CREATE_CONFIRM_PANEL)?;
    app.wait_for(CONFIRM_TITLE)?;
    assert_eq!(
        view_text(&app, CONFIRM_TITLE),
        "Create empty data folder",
        "confirmation title"
    );

    for (row_id, expected) in ROW_IDS.iter().zip(expected_paths(base)) {
        let selector = format!("id:data-location-path-{row_id}");
        assert_eq!(
            view_text(&app, &selector),
            String::from_utf8(expected).expect("UTF-8 fixture path"),
            "confirmation keeps the checked path for {row_id}"
        );
    }
    assert_eq!(
        view_text(&app, CONFIRM_TARGET),
        format!("{base}/nekooffice"),
        "confirmation names the single target"
    );
    assert_eq!(
        view_text(&app, CONFIRM_IMPACT),
        CONFIRM_IMPACT_TEXT,
        "confirmation states the bounded impact"
    );

    app.press(CONFIRM_CANCEL)?;
    wait_absent(&mut app, CREATE_CONFIRM_PANEL)?;
    wait_present(&mut app, CREATE_EMPTY_ROOT)?;
    assert_eq!(view_text(&app, SUMMARY), CHECKED_ABSENT_SUMMARY);
    assert_eq!(
        probe.calls(),
        3,
        "cancelling confirmation must not start another read-only probe"
    );
    // No FreshRootPort is injected in this red-phase contract; disk effects
    // are not inferred from a fabricated zero call count here.
    Ok(())
}

fn assert_no_create_action_for_group(
    group: &str,
    script: Vec<ScriptedCall>,
    statuses: [&str; 3],
    expected_summary: &str,
) -> Result<(), String> {
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    for (row_id, status) in ROW_IDS.iter().zip(statuses) {
        wait_status(&mut app, row_id, status)?;
    }
    wait_summary(&mut app, expected_summary)?;
    assert!(
        !app.screen().matches(CREATE_EMPTY_ROOT)?,
        "{group}: non-absent results must not offer the create action"
    );
    assert!(
        !app.screen().matches(CREATE_CONFIRM_PANEL)?,
        "{group}: non-absent results must not open the confirmation panel"
    );
    Ok(())
}

#[test]
fn non_absent_groups_never_offer_create_action() -> Result<(), String> {
    assert_no_create_action_for_group(
        "marker/reconciliation",
        vec![
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Present),
        ],
        ["absent", "absent", "present-unverified"],
        RECONCILIATION_SUMMARY,
    )?;
    assert_no_create_action_for_group(
        "legacy",
        vec![
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        ["absent", "present-unverified", "absent"],
        LEGACY_MIGRATION_SUMMARY,
    )?;
    assert_no_create_action_for_group(
        "new",
        vec![
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        ["present-unverified", "absent", "absent"],
        NEW_LOCATION_SUMMARY,
    )?;
    assert_no_create_action_for_group(
        "both",
        vec![
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        ["present-unverified", "present-unverified", "absent"],
        CONFLICT_SUMMARY,
    )?;
    assert_no_create_action_for_group(
        "failed",
        vec![
            ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        ["failed", "absent", "absent"],
        INDETERMINATE_SUMMARY,
    )?;
    Ok(())
}
