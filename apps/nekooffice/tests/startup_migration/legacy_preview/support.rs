use super::super::*;
use super::wait_present;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::{Condvar, Mutex};

use nekooffice_migration::{
    RootInventoryEntry, RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing,
    RootInventoryName, RootInventoryPort, RootInventoryRequest, RootInventorySizeTotal,
    RootInventoryTruncation, StartupEnvironment, StartupPlan, plan_from_environment,
};

pub(super) const PREVIEW_ACTION: &str = "id:legacy-preview-action";
pub(super) const PREVIEW_ACTION_TEXT: &str = "Preview legacy data (read-only)";
pub(super) const PREVIEW_PANEL: &str = "id:legacy-preview-panel";
pub(super) const PREVIEW_TITLE: &str = "id:legacy-preview-title";
pub(super) const PREVIEW_NOTE: &str = "id:legacy-preview-note";
pub(super) const PREVIEW_ROOT_LABEL: &str = "id:legacy-preview-root-label";
pub(super) const PREVIEW_ROOT: &str = "id:legacy-preview-root";
pub(super) const PREVIEW_BOUNDARY: &str = "id:legacy-preview-boundary";
pub(super) const PREVIEW_RUNNING_MESSAGE: &str = "id:legacy-preview-running-message";
pub(super) const PREVIEW_RUNNING_NOTE: &str = "id:legacy-preview-running-note";
pub(super) const PREVIEW_CLOSE: &str = "id:legacy-preview-close";
pub(super) const PREVIEW_CANCEL: &str = "id:legacy-preview-cancel";
pub(super) const PREVIEW_RETRY: &str = "id:legacy-preview-retry";
pub(super) const PREVIEW_COUNT: &str = "id:legacy-preview-count";
pub(super) const PREVIEW_TYPES: &str = "id:legacy-preview-types";
pub(super) const PREVIEW_SIZE: &str = "id:legacy-preview-size";
pub(super) const PREVIEW_EMPTY: &str = "id:legacy-preview-empty";
pub(super) const PREVIEW_TRUNCATED: &str = "id:legacy-preview-truncated";
pub(super) const PREVIEW_SYMLINK_NOTE: &str = "id:legacy-preview-symlink-note";
pub(super) const PREVIEW_SPECIAL_NOTE: &str = "id:legacy-preview-special-note";
pub(super) const PREVIEW_ENTRIES: &str = "id:legacy-preview-entries";
pub(super) const PREVIEW_ERROR: &str = "id:legacy-preview-error";

pub(super) const TITLE_TEXT: &str = "Legacy folder preview (read-only)";
pub(super) const NOTE_TEXT: &str =
    "Read-only list of top-level entries in the legacy folder. File contents are not read.";
pub(super) const ROOT_LABEL_TEXT: &str = "Legacy folder (unverified)";
pub(super) const BOUNDARY_TEXT: &str = "No entries or file contents are copied, created, modified, or migrated; filesystem access-time metadata may still be updated.";
pub(super) const RUNNING_MESSAGE_TEXT: &str =
    "Listing top-level entries (read-only). File contents are not read.";
pub(super) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.";
pub(super) const EMPTY_TEXT: &str = "No top-level entries were found.";
pub(super) const TRUNCATED_TEXT: &str =
    "Truncated: only a bounded prefix of top-level entries is shown. More entries may exist.";
pub(super) const SYMLINK_NOTE_TEXT: &str = "Symlink entries are listed without following them.";
pub(super) const SPECIAL_NOTE_TEXT: &str =
    "Special entries are listed from metadata only; they are not opened or read.";
pub(super) const SIZE_OVERFLOW_TEXT: &str =
    "Listed regular-file size total is too large to display safely.";
pub(super) const LEGACY_ROOT_RAW: &str = "/tmp/nko129-app-xdg/dev.nekowite.app";

pub(super) enum Reply {
    Listing(RootInventoryListing),
    Failure(RootInventoryFailure),
    Panic,
}

pub(super) enum Step {
    Immediate(Reply),
    Blocked { gate: Arc<CallGate>, reply: Reply },
}

struct PortState {
    script: Mutex<VecDeque<Step>>,
    requests: Mutex<Vec<RootInventoryRequest>>,
    ready: Condvar,
}

pub(super) struct FakeRootInventoryPort {
    state: Arc<PortState>,
}

impl FakeRootInventoryPort {
    pub(super) fn new(script: Vec<Step>) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(PortState {
                script: Mutex::new(script.into()),
                requests: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        })
    }

    pub(super) fn calls(&self) -> usize {
        self.state.requests.lock().expect("requests lock").len()
    }

    pub(super) fn requests(&self) -> Vec<RootInventoryRequest> {
        self.state.requests.lock().expect("requests lock").clone()
    }

    pub(super) fn request_roots(&self) -> Vec<Vec<u8>> {
        self.requests()
            .iter()
            .map(|request| request.root().as_os_str().as_bytes().to_vec())
            .collect()
    }

    pub(super) fn wait_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut requests = self.state.requests.lock().expect("requests lock");
        while requests.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(requests, left)
                .expect("requests wait");
            requests = guard;
            if result.timed_out() && requests.len() < expected {
                return false;
            }
        }
        true
    }
}

fn respond(reply: Reply) -> Result<RootInventoryListing, RootInventoryFailure> {
    match reply {
        Reply::Listing(listing) => Ok(listing),
        Reply::Failure(failure) => Err(failure),
        Reply::Panic => panic!("scripted inventory panic"),
    }
}

impl RootInventoryPort for FakeRootInventoryPort {
    fn list_top_level(
        &self,
        request: &RootInventoryRequest,
    ) -> Result<RootInventoryListing, RootInventoryFailure> {
        {
            let mut requests = self.state.requests.lock().expect("requests lock");
            requests.push(request.clone());
        }
        self.state.ready.notify_all();
        let step = self
            .state
            .script
            .lock()
            .expect("script lock")
            .pop_front()
            .unwrap_or(Step::Immediate(Reply::Failure(
                RootInventoryFailure::Unavailable,
            )));
        match step {
            Step::Immediate(reply) => respond(reply),
            Step::Blocked { gate, reply } => {
                gate.enter_and_wait();
                respond(reply)
            }
        }
    }
}

pub(super) fn port_arc(port: &Arc<FakeRootInventoryPort>) -> Arc<dyn RootInventoryPort> {
    port.clone()
}

pub(super) fn props_with_port(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeRootInventoryPort>,
) -> AppProps {
    AppProps::new(plan, probe_arc(probe)).with_root_inventory_port(port_arc(port))
}

pub(super) fn props_with_generation_and_port(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    generation: u64,
    port: &Arc<FakeRootInventoryPort>,
) -> AppProps {
    AppProps::with_initial_generation(plan, probe_arc(probe), generation)
        .with_root_inventory_port(port_arc(port))
}

pub(super) fn props_with_ticket_seed(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    seed: u64,
    port: &Arc<FakeRootInventoryPort>,
) -> AppProps {
    props_with_port(plan, probe, port).with_legacy_preview_ticket_seed(seed)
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

pub(super) fn entry(
    name: &[u8],
    kind: RootInventoryEntryKind,
    size_bytes: Option<u64>,
) -> RootInventoryEntry {
    let name = RootInventoryName::new(OsString::from_vec(name.to_vec())).expect("valid name");
    RootInventoryEntry::new(name, kind, size_bytes).expect("valid entry shape")
}

pub(super) fn regular(name: &[u8], size: u64) -> RootInventoryEntry {
    entry(name, RootInventoryEntryKind::RegularFile, Some(size))
}

pub(super) fn directory(name: &[u8]) -> RootInventoryEntry {
    entry(name, RootInventoryEntryKind::Directory, None)
}

pub(super) fn special(name: &[u8], kind: RootInventoryEntryKind) -> RootInventoryEntry {
    entry(name, kind, None)
}

pub(super) fn listing(
    entries: Vec<RootInventoryEntry>,
    truncated: Option<RootInventoryTruncation>,
) -> RootInventoryListing {
    RootInventoryListing::new(entries, truncated).expect("valid listing")
}

pub(super) fn malformed_listing() -> RootInventoryListing {
    // Duplicate raw names: storage's untrusted seam lets the app prove that
    // migration's summary re-validation rejects it as malformed.
    RootInventoryListing::from_untrusted_parts(
        vec![
            (
                OsString::from("duplicate"),
                RootInventoryEntryKind::Directory,
                None,
            ),
            (
                OsString::from("duplicate"),
                RootInventoryEntryKind::Directory,
                None,
            ),
        ],
        None,
        RootInventorySizeTotal::Known(0),
    )
}

pub(super) fn plan_with_base(base: &[u8]) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

pub(super) fn open_legacy_check(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_status(app, "nekooffice", "absent")?;
    wait_status(app, "dev.nekowite.app", "present-unverified")?;
    wait_status(app, "nekooffice.migration", "absent")?;
    wait_summary(app, LEGACY_MIGRATION_SUMMARY)?;
    wait_present(app, PREVIEW_ACTION)?;
    Ok(())
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub(super) fn wait_error(app: &mut Headless, expected: &str) -> Result<(), String> {
    wait_text(app, PREVIEW_ERROR, expected)
}

/// Reopen the check and retry whenever a prior blocked preview worker still
/// holds the shared lease, until a fresh legacy-only action appears.
pub(super) fn open_legacy_check_after_release(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(PREVIEW_ACTION)?
            && view_text(app, PREVIEW_ACTION) == PREVIEW_ACTION_TEXT
        {
            return Ok(());
        }
        let busy = view_text(app, "id:data-location-detail-nekooffice") == BUSY_DETAIL;
        if busy {
            app.press("id:data-location-retry")?;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for legacy preview action; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(super) fn error_text(suffix_body: &str) -> String {
    format!("{suffix_body} No entries or file contents were created, modified, or migrated.")
}
