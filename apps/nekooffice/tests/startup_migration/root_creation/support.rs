use super::*;
use std::collections::VecDeque;
use std::os::unix::ffi::OsStringExt;
use std::sync::{Condvar, Mutex};

use nekooffice_migration::StartupEnvironment;
use nekooffice_migration::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootDirectoryObservation, FreshRootEntries,
    FreshRootEntry, FreshRootGuardState, FreshRootObservation, FreshRootObserveOutcome,
    FreshRootPort, FreshRootRecordFile, FreshRootRecordObservation, FreshRootRefusal,
    FreshRootRequest, ROOT_RECORD_LEAF, RootRecord,
};

pub(super) const CREATE_BUTTON: &str = "id:create-empty-root";
pub(super) const CONFIRM_PANEL: &str = "id:create-root-confirm-panel";
pub(super) const CONFIRM_TITLE: &str = "id:create-root-confirm-title";
pub(super) const CONFIRM_TARGET: &str = "id:create-root-confirm-target";
pub(super) const CONFIRM_IMPACT: &str = "id:create-root-confirm-impact";
pub(super) const CONFIRM_ACTION: &str = "id:create-root-confirm";
pub(super) const CONFIRM_CANCEL: &str = "id:create-root-confirm-cancel";
pub(super) const RUNNING_PANEL: &str = "id:create-root-running-panel";
pub(super) const RUNNING_CANCEL: &str = "id:create-root-running-cancel";
pub(super) const RUNNING_CLOSE: &str = "id:create-root-running-close";
pub(super) const RESULT_PANEL: &str = "id:create-root-result-panel";
pub(super) const RESULT_KIND: &str = "id:create-root-result-kind";
pub(super) const RESULT_MESSAGE: &str = "id:create-root-result-message";
pub(super) const RESULT_RETRY: &str = "id:create-root-retry";
pub(super) const RESULT_CLOSE: &str = "id:create-root-close";
pub(super) const OBSERVE_BUTTON: &str = "id:observe-existing-root";
pub(super) const OBSERVE_PANEL: &str = "id:observe-root-panel";
pub(super) const OBSERVE_KIND: &str = "id:observe-root-result-kind";
pub(super) const OBSERVE_MESSAGE: &str = "id:observe-root-result-message";
pub(super) const OBSERVE_CLOSE: &str = "id:observe-root-close";

pub(super) const CREATE_BUTTON_TEXT: &str = "Create empty data folder…";
pub(super) const CONFIRM_TITLE_TEXT: &str = "Create empty data folder";
pub(super) const SUCCESS_TEXT: &str =
    "Empty folder structure observed; settings, documents and services are not connected.";
pub(super) const OBSERVED_TEXT: &str =
    "Empty folder record structure observed; no service permission granted.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObservationFault {
    GuardPresent,
    EntriesExtra,
    RecordAbsent,
    RecordNotRegular,
    RecordWrongTarget,
    RecordInvalid,
    BaseSyncUnconfirmed,
    CommitUnconfirmed,
    DirectoryPermissions,
    DirectoryOwner,
    DirectoryIdentity,
    DirectoryNotDirectory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reply {
    Success,
    Fault(ObservationFault),
    Refused(FreshRootRefusal),
    AlreadyPresent,
    MayHaveChanged,
    Indeterminate,
    Panic,
    CancelledBeforeMkdir,
    ResidueOnCancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObserveReply {
    Success,
    Indeterminate,
    InvalidStructure,
}

pub(super) enum CreateStep {
    Immediate(Reply),
    Blocked { gate: Arc<CallGate>, reply: Reply },
}

pub(super) enum ObserveStep {
    Immediate(ObserveReply),
}

#[derive(Clone)]
pub(super) struct CreateCall {
    pub(super) request: FreshRootRequest,
    pub(super) cancelled_after_wait: Option<bool>,
}

struct PortState {
    creates: Mutex<Vec<CreateCall>>,
    create_ready: Condvar,
    observes: Mutex<Vec<FreshRootRequest>>,
    observe_ready: Condvar,
    script: Mutex<VecDeque<CreateStep>>,
    observe_script: Mutex<VecDeque<ObserveStep>>,
}

pub(super) struct FakeFreshRootPort {
    state: Arc<PortState>,
}

impl FakeFreshRootPort {
    pub(super) fn new(script: Vec<CreateStep>) -> Arc<Self> {
        Self::with_observe_script(script, Vec::new())
    }

    pub(super) fn with_observe_script(
        script: Vec<CreateStep>,
        observe_script: Vec<ObserveStep>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(PortState {
                creates: Mutex::new(Vec::new()),
                create_ready: Condvar::new(),
                observes: Mutex::new(Vec::new()),
                observe_ready: Condvar::new(),
                script: Mutex::new(script.into()),
                observe_script: Mutex::new(observe_script.into()),
            }),
        })
    }

    pub(super) fn create_count(&self) -> usize {
        self.state.creates.lock().expect("creates lock").len()
    }

    pub(super) fn creates(&self) -> Vec<CreateCall> {
        self.state.creates.lock().expect("creates lock").clone()
    }

    pub(super) fn wait_creates(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut creates = self.state.creates.lock().expect("creates lock");
        while creates.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .create_ready
                .wait_timeout(creates, left)
                .expect("create wait");
            creates = guard;
            if result.timed_out() && creates.len() < expected {
                return false;
            }
        }
        true
    }

    pub(super) fn wait_for_cancel_observation(
        &self,
        index: usize,
        timeout: Duration,
    ) -> Option<bool> {
        let deadline = Instant::now() + timeout;
        let mut creates = self.state.creates.lock().expect("creates lock");
        loop {
            if let Some(value) = creates
                .get(index)
                .and_then(|call| call.cancelled_after_wait)
            {
                return Some(value);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            let (guard, result) = self
                .state
                .create_ready
                .wait_timeout(creates, left)
                .expect("create wait");
            creates = guard;
            if result.timed_out()
                && creates
                    .get(index)
                    .and_then(|c| c.cancelled_after_wait)
                    .is_none()
            {
                return None;
            }
        }
    }

    pub(super) fn observe_count(&self) -> usize {
        self.state.observes.lock().expect("observes lock").len()
    }

    pub(super) fn observe_requests(&self) -> Vec<FreshRootRequest> {
        self.state.observes.lock().expect("observes lock").clone()
    }
}

fn valid_observation(request: &FreshRootRequest) -> FreshRootObservation {
    let record = FreshRootRecordFile::new(true, request.record_bytes().to_vec())
        .expect("bounded fixture record");
    FreshRootObservation::new(
        FreshRootEntries::One(FreshRootEntry::new(ROOT_RECORD_LEAF).expect("record leaf")),
        FreshRootRecordObservation::Present(record),
        [FreshRootGuardState::Absent; 2],
        FreshRootDirectoryObservation::new(17, 23, 1000, 0o040700, true, true, true),
        true,
        true,
    )
}

fn fault_observation(fault: ObservationFault, request: &FreshRootRequest) -> FreshRootObservation {
    let entries =
        || FreshRootEntries::One(FreshRootEntry::new(ROOT_RECORD_LEAF).expect("record leaf"));
    let record_file = |regular: bool, bytes: Vec<u8>| {
        FreshRootRecordFile::new(regular, bytes).expect("bounded fixture record")
    };
    let record = |regular: bool, bytes: Vec<u8>| {
        FreshRootRecordObservation::Present(record_file(regular, bytes))
    };
    let dir = |mode: u32, is_dir: bool, owner: bool, path: bool| {
        FreshRootDirectoryObservation::new(17, 23, 1000, mode, is_dir, owner, path)
    };
    let obs = |entries, record, guards, dir, sync, commit| {
        FreshRootObservation::new(entries, record, guards, dir, sync, commit)
    };
    let good_entries = entries();
    let good_record = record(true, request.record_bytes().to_vec());
    let absent = [FreshRootGuardState::Absent; 2];
    let good_dir = dir(0o040700, true, true, true);
    match fault {
        ObservationFault::GuardPresent => obs(
            good_entries,
            good_record,
            [FreshRootGuardState::Present, FreshRootGuardState::Absent],
            good_dir,
            true,
            true,
        ),
        ObservationFault::EntriesExtra => obs(
            FreshRootEntries::One(FreshRootEntry::new("extra").expect("extra")),
            good_record,
            absent,
            good_dir,
            true,
            true,
        ),
        ObservationFault::RecordAbsent => obs(
            good_entries,
            FreshRootRecordObservation::Absent,
            absent,
            good_dir,
            true,
            true,
        ),
        ObservationFault::RecordNotRegular => obs(
            good_entries,
            record(false, request.record_bytes().to_vec()),
            absent,
            good_dir,
            true,
            true,
        ),
        ObservationFault::RecordWrongTarget => obs(
            good_entries,
            record(
                true,
                RootRecord::fresh_empty(b"/other-root/nekooffice")
                    .expect("other record")
                    .encode(),
            ),
            absent,
            good_dir,
            true,
            true,
        ),
        ObservationFault::RecordInvalid => obs(
            good_entries,
            record(true, b"corrupt-record".to_vec()),
            absent,
            good_dir,
            true,
            true,
        ),
        ObservationFault::BaseSyncUnconfirmed => {
            obs(good_entries, good_record, absent, good_dir, false, true)
        }
        ObservationFault::CommitUnconfirmed => {
            obs(good_entries, good_record, absent, good_dir, true, false)
        }
        ObservationFault::DirectoryPermissions => obs(
            good_entries,
            good_record,
            absent,
            dir(0o040755, true, true, true),
            true,
            true,
        ),
        ObservationFault::DirectoryOwner => obs(
            good_entries,
            good_record,
            absent,
            dir(0o040700, true, false, true),
            true,
            true,
        ),
        ObservationFault::DirectoryIdentity => obs(
            good_entries,
            good_record,
            absent,
            dir(0o040700, true, true, false),
            true,
            true,
        ),
        ObservationFault::DirectoryNotDirectory => obs(
            good_entries,
            good_record,
            absent,
            dir(0o040700, false, true, true),
            true,
            true,
        ),
    }
}

fn respond(
    reply: Reply,
    request: &FreshRootRequest,
    cancel: &CancelFlag,
) -> FreshRootCreateOutcome {
    match reply {
        Reply::Success => FreshRootCreateOutcome::CreatedConfirmed(valid_observation(request)),
        Reply::Fault(fault) => {
            FreshRootCreateOutcome::CreatedConfirmed(fault_observation(fault, request))
        }
        Reply::Refused(reason) => FreshRootCreateOutcome::RefusedNoChange(reason),
        Reply::AlreadyPresent => FreshRootCreateOutcome::AlreadyPresent,
        Reply::MayHaveChanged => FreshRootCreateOutcome::MayHaveChanged,
        Reply::Indeterminate => FreshRootCreateOutcome::Indeterminate,
        Reply::Panic => panic!("scripted fresh-root create panic"),
        Reply::CancelledBeforeMkdir => {
            if cancel.is_cancelled() {
                FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Cancelled)
            } else {
                FreshRootCreateOutcome::CreatedConfirmed(valid_observation(request))
            }
        }
        Reply::ResidueOnCancel => {
            if cancel.is_cancelled() {
                FreshRootCreateOutcome::MayHaveChanged
            } else {
                FreshRootCreateOutcome::CreatedConfirmed(valid_observation(request))
            }
        }
    }
}

fn respond_observe(reply: ObserveReply, request: &FreshRootRequest) -> FreshRootObserveOutcome {
    match reply {
        ObserveReply::Success => FreshRootObserveOutcome::Observed(valid_observation(request)),
        ObserveReply::Indeterminate => FreshRootObserveOutcome::Indeterminate,
        ObserveReply::InvalidStructure => FreshRootObserveOutcome::Observed(fault_observation(
            ObservationFault::GuardPresent,
            request,
        )),
    }
}

impl FreshRootPort for FakeFreshRootPort {
    fn create(&self, request: &FreshRootRequest, cancel: &CancelFlag) -> FreshRootCreateOutcome {
        let index = {
            let mut creates = self.state.creates.lock().expect("creates lock");
            let index = creates.len();
            creates.push(CreateCall {
                request: request.clone(),
                cancelled_after_wait: None,
            });
            index
        };
        self.state.create_ready.notify_all();
        let step = self
            .state
            .script
            .lock()
            .expect("script lock")
            .pop_front()
            .unwrap_or(CreateStep::Immediate(Reply::Indeterminate));
        match step {
            CreateStep::Immediate(reply) => respond(reply, request, cancel),
            CreateStep::Blocked { gate, reply } => {
                gate.enter_and_wait();
                let cancelled = cancel.is_cancelled();
                if let Ok(mut creates) = self.state.creates.lock()
                    && let Some(call) = creates.get_mut(index)
                {
                    call.cancelled_after_wait = Some(cancelled);
                }
                self.state.create_ready.notify_all();
                respond(reply, request, cancel)
            }
        }
    }

    fn observe(&self, request: &FreshRootRequest) -> FreshRootObserveOutcome {
        {
            let mut observes = self.state.observes.lock().expect("observes lock");
            observes.push(request.clone());
        }
        self.state.observe_ready.notify_all();
        let step = self
            .state
            .observe_script
            .lock()
            .expect("observe script lock")
            .pop_front()
            .unwrap_or(ObserveStep::Immediate(ObserveReply::Indeterminate));
        let ObserveStep::Immediate(reply) = step;
        respond_observe(reply, request)
    }
}

pub(super) fn fake_port_arc(port: &Arc<FakeFreshRootPort>) -> Arc<dyn FreshRootPort> {
    port.clone()
}

pub(super) fn props_with_port(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeFreshRootPort>,
) -> AppProps {
    AppProps::new(plan, probe_arc(probe)).with_fresh_root_port(fake_port_arc(port))
}

pub(super) fn props_with_generation_and_port(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    generation: u64,
    port: &Arc<FakeFreshRootPort>,
) -> AppProps {
    AppProps::with_initial_generation(plan, probe_arc(probe), generation)
        .with_fresh_root_port(fake_port_arc(port))
}

pub(super) fn all_absent_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn plan_with_base(base: &[u8]) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

pub(super) fn open_check_absent(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_all_statuses(app, "absent")?;
    wait_summary(app, CHECKED_ABSENT_SUMMARY)?;
    Ok(())
}

pub(super) fn open_confirm(app: &mut Headless) -> Result<(), String> {
    open_check_absent(app)?;
    wait_present(app, CREATE_BUTTON)?;
    app.press(CREATE_BUTTON)?;
    wait_present(app, CONFIRM_PANEL)?;
    Ok(())
}

pub(super) fn confirm_and_wait_result(app: &mut Headless) -> Result<(), String> {
    app.press(CONFIRM_ACTION)?;
    wait_present(app, RESULT_PANEL)
}

pub(super) fn wait_result_kind(app: &mut Headless, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, RESULT_KIND) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for result kind {expected}; got {:?}; texts: {:?}",
                view_text(app, RESULT_KIND),
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(super) fn wait_observe_kind(app: &mut Headless, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, OBSERVE_KIND) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for observe kind {expected}; got {:?}; texts: {:?}",
                view_text(app, OBSERVE_KIND),
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(super) fn assert_no_forbidden_success_words(message: &str, context: &str) {
    let lower = message.to_lowercase();
    for forbidden in [
        "success",
        "verified",
        "migrated",
        "created",
        "unchanged",
        "nothing was changed",
    ] {
        assert!(
            !lower.contains(forbidden),
            "{context}: message contains forbidden {forbidden:?}: {message}"
        );
    }
}

pub(super) fn wait_all_absent_retrying_busy(app: &mut Headless) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let all_absent = ROW_IDS
            .iter()
            .all(|row_id| view_text(app, &format!("id:data-location-status-{row_id}")) == "absent");
        if all_absent && view_text(app, SUMMARY) == CHECKED_ABSENT_SUMMARY {
            return Ok(());
        }
        let busy =
            view_text(app, &format!("id:data-location-detail-{}", ROW_IDS[0])) == BUSY_DETAIL;
        if busy {
            app.press("id:data-location-retry")?;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for all absent; texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}
