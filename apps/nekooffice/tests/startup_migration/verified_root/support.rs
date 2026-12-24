use super::*;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use nekooffice_migration::fresh_root::{CancelFlag, FreshRootRequest, RootRecord};
use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, VerificationGeneration, VerifiedRoot,
    VerifiedRootOutcome, VerifiedRootPort, VerifiedRootRefusal,
};

pub(super) const CREATE_ACTION: &str = "id:create-verified-root";
pub(super) const VERIFY_ACTION: &str = "id:verify-verified-root";
pub(super) const CONFIRM_PANEL: &str = "id:verified-root-confirm-panel";
pub(super) const CONFIRM_TITLE: &str = "id:verified-root-confirm-title";
pub(super) const CONFIRM_TARGET: &str = "id:verified-root-confirm-target";
pub(super) const CONFIRM_IMPACT: &str = "id:verified-root-confirm-impact";
pub(super) const CONFIRM_ACTION: &str = "id:verified-root-confirm";
pub(super) const CONFIRM_CANCEL: &str = "id:verified-root-confirm-cancel";
pub(super) const RUNNING_PANEL: &str = "id:verified-root-running-panel";
pub(super) const RUNNING_TITLE: &str = "id:verified-root-running-title";
pub(super) const RUNNING_MESSAGE: &str = "id:verified-root-running-message";
pub(super) const RUNNING_CANCEL: &str = "id:verified-root-running-cancel";
pub(super) const RUNNING_CLOSE: &str = "id:verified-root-running-close";
pub(super) const RESULT_PANEL: &str = "id:verified-root-result-panel";
pub(super) const RESULT_KIND: &str = "id:verified-root-result-kind";
pub(super) const RESULT_MESSAGE: &str = "id:verified-root-result-message";
pub(super) const RESULT_RETRY: &str = "id:verified-root-retry";
pub(super) const RESULT_CLOSE: &str = "id:verified-root-close";
pub(super) const READY_PANEL: &str = "id:verified-root-ready-panel";
pub(super) const READY_STATUS: &str = "id:root-ready-status";
pub(super) const READY_TARGET: &str = "id:root-ready-target";
pub(super) const RECHECK: &str = "id:root-recheck";
pub(super) const INVALID_PANEL: &str = "id:verified-root-invalid-panel";
pub(super) const INVALID_STATUS: &str = "id:root-invalid-status";

pub(super) const READY_TEXT: &str =
    "Data folder authorized for this session. Settings, documents and services are not connected.";
pub(super) const INVALID_TEXT: &str = "The data folder authorization is no longer current; settings, documents and services are not connected.";
pub(super) const CREATE_TITLE_TEXT: &str = "Create and use data folder";
pub(super) const VERIFY_TITLE_TEXT: &str = "Verify and use data folder";
pub(super) const CREATE_IMPACT_TEXT: &str = "This creates only the empty data folder and its root record, then authorizes the folder for this session. No files are migrated or opened, and no settings, documents or services are connected.";
pub(super) const VERIFY_IMPACT_TEXT: &str = "This verifies the existing data folder record and authorizes it for this session. Nothing is created, overwritten or deleted, and no settings, documents or services are connected.";
pub(super) const REFUSED_CREATE_TEXT: &str =
    "The data folder was not authorized; nothing was created or changed.";
pub(super) const REFUSED_VERIFY_TEXT: &str = "The existing data folder was not authorized; nothing was created, overwritten or deleted, and no settings or services are connected.";
pub(super) const CANCELLED_TEXT: &str =
    "Data folder authorization was cancelled; no folder or record was changed.";
pub(super) const MAY_HAVE_CHANGED_TEXT: &str = "The folder or root record may have been created but could not be confirmed; it was not authorized, nothing was removed, and no settings or services are connected.";
pub(super) const INDETERMINATE_TEXT: &str = "The existing data folder could not be verified; it was not authorized or changed, and no settings or services are connected.";
pub(super) const EXHAUSTED_TEXT: &str = "Could not start data-folder authorization because the in-memory ticket or generation is exhausted; no folder or record was changed.";
pub(super) const WORKER_PANIC_CREATE_TEXT: &str = "The folder or root record may have been created but could not be confirmed; it was not authorized, nothing was removed, and no settings or services are connected.";
pub(super) const RUNNING_TEXT: &str = "Authorizing the checked data folder for this session…";
pub(super) const CANCEL_REQUESTED_TEXT: &str =
    "Cancellation requested; waiting for the authorization operation to stop…";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Real,
    RealIgnoringCancel,
    Refused(VerifiedRootRefusal),
    MayHaveChanged,
    Indeterminate,
    Panic,
}

pub(super) enum CallStep {
    Immediate(Reply),
    Blocked {
        gate: Arc<VerifiedGate>,
        reply: Reply,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CheckReply {
    Real,
    Current,
    Stale,
    Panic,
}

pub(super) enum CheckStep {
    Immediate(CheckReply),
    Blocked {
        gate: Arc<VerifiedGate>,
        reply: CheckReply,
    },
}

pub(super) struct VerifiedGate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl VerifiedGate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    pub(super) fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    pub(super) fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.1 = true;
        self.ready.notify_all();
    }

    pub(super) fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate lock");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }
}

pub(super) struct VerifiedReleaseOnDrop(pub(super) Arc<VerifiedGate>);

impl Drop for VerifiedReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[derive(Clone)]
pub(super) struct PortCall {
    pub(super) target: OsString,
    pub(super) generation: u64,
    pub(super) cancel: CancelFlag,
}

struct PortState {
    create_script: Mutex<VecDeque<CallStep>>,
    verify_script: Mutex<VecDeque<CallStep>>,
    check_script: Mutex<VecDeque<CheckStep>>,
    creates: Mutex<Vec<PortCall>>,
    verifies: Mutex<Vec<PortCall>>,
    checks: Mutex<usize>,
    ready: Condvar,
}

#[derive(Clone)]
pub(super) struct FakeVerifiedRootPort {
    state: Arc<PortState>,
}

impl FakeVerifiedRootPort {
    pub(super) fn new(
        create_script: Vec<CallStep>,
        verify_script: Vec<CallStep>,
        check_script: Vec<CheckStep>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(PortState {
                create_script: Mutex::new(create_script.into()),
                verify_script: Mutex::new(verify_script.into()),
                check_script: Mutex::new(check_script.into()),
                creates: Mutex::new(Vec::new()),
                verifies: Mutex::new(Vec::new()),
                checks: Mutex::new(0),
                ready: Condvar::new(),
            }),
        })
    }

    pub(super) fn creates(&self) -> Vec<PortCall> {
        self.state.creates.lock().expect("creates").clone()
    }

    pub(super) fn verifies(&self) -> Vec<PortCall> {
        self.state.verifies.lock().expect("verifies").clone()
    }

    pub(super) fn wait_creates(&self, expected: usize, timeout: Duration) -> bool {
        wait_vec(&self.state.ready, &self.state.creates, expected, timeout)
    }

    pub(super) fn wait_verifies(&self, expected: usize, timeout: Duration) -> bool {
        wait_vec(&self.state.ready, &self.state.verifies, expected, timeout)
    }

    pub(super) fn wait_checks(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut checks = self.state.checks.lock().expect("checks");
        while *checks < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(checks, left)
                .expect("checks wait");
            checks = guard;
            if result.timed_out() && *checks < expected {
                return false;
            }
        }
        true
    }

    fn respond(
        &self,
        create: bool,
        reply: Reply,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        let port = LinuxVerifiedRootPort::new();
        match reply {
            Reply::Real => {
                if create {
                    port.create_fresh(request, generation, cancel)
                } else {
                    port.verify_existing(request, generation, cancel)
                }
            }
            Reply::RealIgnoringCancel => {
                let fresh_cancel = CancelFlag::new();
                if create {
                    port.create_fresh(request, generation, &fresh_cancel)
                } else {
                    port.verify_existing(request, generation, &fresh_cancel)
                }
            }
            Reply::Refused(reason) => VerifiedRootOutcome::Refused(reason),
            Reply::MayHaveChanged => VerifiedRootOutcome::MayHaveChanged,
            Reply::Indeterminate => VerifiedRootOutcome::Indeterminate,
            Reply::Panic => panic!("scripted verified-root worker panic"),
        }
    }

    fn run_call(
        &self,
        create: bool,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        let call = PortCall {
            target: request.target_path(),
            generation: generation.get(),
            cancel: cancel.clone(),
        };
        if create {
            self.state.creates.lock().expect("creates").push(call);
        } else {
            self.state.verifies.lock().expect("verifies").push(call);
        }
        self.state.ready.notify_all();
        let step = if create {
            self.state
                .create_script
                .lock()
                .expect("create script")
                .pop_front()
        } else {
            self.state
                .verify_script
                .lock()
                .expect("verify script")
                .pop_front()
        }
        .unwrap_or(CallStep::Immediate(Reply::Indeterminate));
        match step {
            CallStep::Immediate(reply) => self.respond(create, reply, request, generation, cancel),
            CallStep::Blocked { gate, reply } => {
                gate.enter_and_wait();
                self.respond(create, reply, request, generation, cancel)
            }
        }
    }
}

fn wait_vec(
    ready: &Condvar,
    list: &Mutex<Vec<PortCall>>,
    expected: usize,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    let mut calls = list.lock().expect("calls lock");
    while calls.len() < expected {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        let (guard, result) = ready.wait_timeout(calls, left).expect("calls wait");
        calls = guard;
        if result.timed_out() && calls.len() < expected {
            return false;
        }
    }
    true
}

impl VerifiedRootPort for FakeVerifiedRootPort {
    fn create_fresh(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        self.run_call(true, request, generation, cancel)
    }

    fn verify_existing(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        self.run_call(false, request, generation, cancel)
    }

    fn check_current(&self, root: &VerifiedRoot) -> RootCurrentState {
        *self.state.checks.lock().expect("checks") += 1;
        self.state.ready.notify_all();
        let step = self
            .state
            .check_script
            .lock()
            .expect("check script")
            .pop_front()
            .unwrap_or(CheckStep::Immediate(CheckReply::Real));
        let (reply, gate) = match step {
            CheckStep::Immediate(reply) => (reply, None),
            CheckStep::Blocked { gate, reply } => (reply, Some(gate)),
        };
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        match reply {
            CheckReply::Real => LinuxVerifiedRootPort::new().check_current(root),
            CheckReply::Current => RootCurrentState::Current,
            CheckReply::Stale => RootCurrentState::Stale,
            CheckReply::Panic => panic!("scripted verified-root recheck panic"),
        }
    }
}

pub(super) fn port_arc(port: &Arc<FakeVerifiedRootPort>) -> Arc<dyn VerifiedRootPort> {
    port.clone()
}

static NEXT_BASE: AtomicU64 = AtomicU64::new(0);

pub(super) fn fresh_base(tag: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-verified-root-app");
    std::fs::create_dir_all(&base).expect("fixture base");
    let base = std::fs::canonicalize(base).expect("canonical fixture base");
    let dir = base.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT_BASE.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("case dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("case dir mode");
    dir
}

pub(super) fn base_string(base: &Path) -> String {
    base.to_str().expect("utf8 base").to_owned()
}

fn request_for(base: &Path) -> FreshRootRequest {
    let target = base.join("nekooffice");
    let target_bytes = target.as_os_str().as_bytes().to_vec();
    let record = RootRecord::fresh_empty(target_bytes)
        .expect("record")
        .encode();
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("fixture request")
}

pub(super) fn prepare_existing_root(base: &Path) {
    let request = request_for(base);
    let port = LinuxVerifiedRootPort::new();
    let outcome = port.create_fresh(
        &request,
        VerificationGeneration::new(1).expect("generation"),
        &CancelFlag::new(),
    );
    assert!(matches!(outcome, VerifiedRootOutcome::Authorized(_)));
}

pub(super) fn plan_for_base(base: &str) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

pub(super) fn all_absent_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn new_only_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn app_props(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: Arc<dyn VerifiedRootPort>,
) -> AppProps {
    AppProps::new(plan, probe_arc(probe)).with_verified_root_port(port)
}

pub(super) fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| app.screen().matches(selector).unwrap_or(false),
        &format!("{selector} present"),
    )
}

pub(super) fn wait_absent(app: &mut Headless, selector: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| !app.screen().matches(selector).unwrap_or(true),
        &format!("{selector} absent"),
    )
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub(super) fn present(app: &Headless, selector: &str) -> bool {
    app.screen().matches(selector).unwrap_or(false)
}

pub(super) fn assert_visible(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.size.width.0 > 0.0
            && bounds.size.height.0 > 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must fit 960x640: {bounds:?}"
    );
    Ok(())
}
