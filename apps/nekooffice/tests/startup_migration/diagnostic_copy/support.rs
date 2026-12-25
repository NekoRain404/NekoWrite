use super::super::*;
use super::wait_present;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::migration_intent::{
    MarkerFileBytes, MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MigrationIntentBinding,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, StartupEnvironment, StartupPlan, plan_from_environment,
};
use nsh_core::clipboard::{ClipboardBackend, MemoryClipboard};
use nsh_core::element::Root;

pub(super) const CHECK_COPY: &str = "id:data-location-copy-report";
pub(super) const CHECK_COPY_TEXT: &str = "Copy check report";
pub(super) const REVIEW_COPY: &str = "id:reconciliation-copy-report";
pub(super) const REVIEW_COPY_TEXT: &str = "Copy review report";
pub(super) const PENDING: &str = "id:diagnostic-copy-pending";
pub(super) const STATUS: &str = "id:diagnostic-copy-status";
pub(super) const ERROR: &str = "id:diagnostic-copy-error";
pub(super) const REQUESTED_TEXT: &str =
    "Clipboard copy requested; the platform does not confirm whether the clipboard accepted it.";
pub(super) const WRITTEN_TEXT: &str = "Report copied to the clipboard.";
pub(super) const FAILED_TEXT: &str = "The clipboard refused the copy; no report was copied.";
pub(super) const TICKET_EXHAUSTED_TEXT: &str =
    "Could not copy the report because the in-memory ticket is exhausted.";
pub(super) const RECONCILIATION_ACTION: &str = "id:reconciliation-action";
pub(super) const RECONCILIATION_OUTCOME: &str = "id:reconciliation-outcome-panel";
pub(super) const RECONCILIATION_RUNNING: &str = "id:reconciliation-running-panel";

pub(super) fn headless_with_root(
    root: Root,
    clipboard: Option<Arc<dyn ClipboardBackend>>,
) -> Result<Headless, String> {
    headless_with_root_idiom(root, clipboard, Idiom::Desktop)
}

pub(super) fn headless_with_root_idiom(
    root: Root,
    clipboard: Option<Arc<dyn ClipboardBackend>>,
    idiom: Idiom,
) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        clipboard,
        ..EngineConfig::new(root)
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

pub(super) fn start_with_clipboard(
    props: AppProps,
    clipboard: Option<Arc<dyn ClipboardBackend>>,
) -> Result<Headless, String> {
    headless_with_root(
        app_root(props.with_system_locale_port(Arc::new(FixedEnglish))),
        clipboard,
    )
}

pub(super) struct CountingClipboard {
    inner: MemoryClipboard,
    writes: AtomicUsize,
}

impl CountingClipboard {
    pub(super) fn new() -> Self {
        Self {
            inner: MemoryClipboard::new(None),
            writes: AtomicUsize::new(0),
        }
    }

    pub(super) fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }
}

impl ClipboardBackend for CountingClipboard {
    fn text(&self) -> Option<String> {
        self.inner.text()
    }

    fn set_text(&self, text: Option<String>) {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.set_text(text);
    }
}

pub(super) enum InspectStep {
    Immediate(Result<MarkerInspectOutcome, MarkerSlotFailure>),
    Blocked {
        gate: Arc<CallGate>,
        outcome: Result<MarkerInspectOutcome, MarkerSlotFailure>,
    },
}

pub(super) struct FakeMarkerSlotPort {
    steps: Mutex<VecDeque<InspectStep>>,
}

impl FakeMarkerSlotPort {
    pub(super) fn new(steps: Vec<InspectStep>) -> Arc<Self> {
        Arc::new(Self {
            steps: Mutex::new(steps.into()),
        })
    }
}

impl MarkerSlotPort for FakeMarkerSlotPort {
    fn bind_commit_port(
        &self,
        _: &MarkerSlotRequest,
    ) -> Result<Box<dyn nekooffice_migration::persisted_intent::CommitPort + Send>, MarkerSlotFailure>
    {
        Err(MarkerSlotFailure::Unavailable)
    }

    fn inspect(&self, _: &MarkerSlotRequest) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        let step = self
            .steps
            .lock()
            .expect("steps lock")
            .pop_front()
            .unwrap_or(InspectStep::Immediate(Err(MarkerSlotFailure::Unavailable)));
        match step {
            InspectStep::Immediate(outcome) => outcome,
            InspectStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
        }
    }
}

pub(super) fn present_marker(
    bytes: impl Into<Vec<u8>>,
) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    Ok(MarkerInspectOutcome::Present(
        MarkerFileBytes::new(bytes.into()).expect("bounded marker bytes"),
    ))
}

pub(super) fn legacy_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn all_absent_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn marker_present_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Present),
    ]
}

pub(super) fn record_bytes_for_plan(plan: &StartupPlan) -> Vec<u8> {
    let preflight = Preflight::from_plan(plan).expect("valid plan");
    let outcomes: Vec<CandidateOutcome> = preflight
        .targets()
        .into_iter()
        .zip([
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ])
        .map(|(target, status)| CandidateOutcome {
            id: target.id,
            status,
        })
        .collect();
    MigrationIntentBinding::from_checked_legacy(&preflight, &outcomes, 1, 2)
        .expect("binding")
        .record_bytes()
}

pub(super) fn alternate_plan() -> StartupPlan {
    plan_from_environment(StartupEnvironment {
        xdg_data_home: Some("/tmp/nko-other-base".into()),
        home: None,
    })
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub(super) fn open_check_legacy(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_status(app, "nekooffice", "absent")?;
    wait_status(app, "dev.nekowite.app", "present-unverified")?;
    wait_status(app, "nekooffice.migration", "absent")?;
    wait_summary(app, LEGACY_MIGRATION_SUMMARY)?;
    Ok(())
}

pub(super) fn open_check_all_absent(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_all_statuses(app, "absent")?;
    wait_summary(app, CHECKED_ABSENT_SUMMARY)?;
    Ok(())
}

pub(super) fn open_review_outcome(
    app: &mut Headless,
    wait_running: Option<Arc<CallGate>>,
) -> Result<(), String> {
    open_panel(app)?;
    wait_status(app, "nekooffice", "absent")?;
    wait_status(app, "dev.nekowite.app", "present-unverified")?;
    wait_status(app, "nekooffice.migration", "present-unverified")?;
    wait_summary(app, RECONCILIATION_SUMMARY)?;
    wait_present(app, RECONCILIATION_ACTION)?;
    app.press(RECONCILIATION_ACTION)?;
    if let Some(gate) = wait_running {
        wait_present(app, RECONCILIATION_RUNNING)?;
        assert!(gate.wait_entered(Duration::from_secs(5)));
        gate.release();
    }
    wait_present(app, RECONCILIATION_OUTCOME)?;
    wait_present(app, REVIEW_COPY)?;
    Ok(())
}

pub(super) fn expected_legacy_report() -> String {
    let labels = [
        (
            "NekoOffice data location (XDG_DATA_HOME/nekooffice)",
            "/tmp/nko129-app-xdg/nekooffice",
            "absent",
        ),
        (
            "Legacy NekoOffice data location (XDG_DATA_HOME/dev.nekowite.app)",
            "/tmp/nko129-app-xdg/dev.nekowite.app",
            "present-unverified",
        ),
        (
            "Pending migration intent marker (XDG_DATA_HOME/nekooffice.migration)",
            "/tmp/nko129-app-xdg/nekooffice.migration",
            "absent",
        ),
    ];
    let mut report = String::from(
        "NekoOffice data location check (read-only)\nSummary: Review migration from the legacy location to the proposed location. Nothing will be copied now.\nWarnings:\n- none\nChecked entries:\n",
    );
    for (label, path, status) in labels {
        report.push_str(&format!(
            "- {label}\n  Path: {path}\n  Status: {status}\n  Detail: \n"
        ));
    }
    report.push_str(
        "Report boundary: Read-only report; no location was selected, verified, created, or migrated.\n",
    );
    report
}
