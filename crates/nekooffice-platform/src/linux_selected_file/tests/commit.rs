use std::sync::{Arc, Mutex};

use nekooffice_storage::selected_file::CancelFlag;
use nekooffice_storage::{
    Candidate, CommitPort, Fingerprint, InspectOutcome, LeaseObservation, PublishGuard,
    PublishOutcome, ReadBackOutcome, RefusalReason, StageOutcome, Staged, SyncOutcome,
    TargetIdentity, TargetObservation,
};

use super::*;
use crate::linux_file_commit::CommittedObservationSource;
use crate::linux_selected_file::commit::{commit_with_port, commit_with_port_with_baseline};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Script {
    Commit,
    InspectPresent,
    InspectFailed,
    PublishTargetChanged,
    PublishUnsafeReplace,
    StageFailed,
    PublishUnknown,
    CancelAfterStage,
    CancelAfterPublish,
}

struct ScriptedPort {
    script: Script,
    cancel: CancelFlag,
    seen: Arc<Mutex<Vec<String>>>,
    observation: Option<(TargetIdentity, Fingerprint)>,
}

impl ScriptedPort {
    fn new(script: Script, cancel: CancelFlag) -> (Self, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                script,
                cancel,
                seen: Arc::clone(&seen),
                observation: None,
            },
            seen,
        )
    }

    fn with_observation(mut self, observation: Option<(TargetIdentity, Fingerprint)>) -> Self {
        self.observation = observation;
        self
    }

    fn record(&self, attempt: &nekooffice_storage::AttemptId) {
        self.seen
            .lock()
            .expect("scripted seen lock")
            .push(attempt.0.clone());
    }
}

impl CommittedObservationSource for ScriptedPort {
    fn take_committed_observation(
        &mut self,
        attempt: &nekooffice_storage::AttemptId,
    ) -> Option<(TargetIdentity, Fingerprint)> {
        self.record(attempt);
        self.observation.take()
    }
}

impl CommitPort for ScriptedPort {
    fn stage(
        &mut self,
        attempt: &nekooffice_storage::AttemptId,
        _candidate: &Candidate,
    ) -> StageOutcome {
        self.record(attempt);
        if self.script == Script::StageFailed {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        }
        if self.script == Script::CancelAfterStage {
            self.cancel.cancel();
        }
        StageOutcome::Persisted(Fingerprint("scripted-fingerprint".to_owned()))
    }

    fn inspect(&mut self, _attempt: &nekooffice_storage::AttemptId) -> InspectOutcome {
        match self.script {
            Script::InspectFailed => InspectOutcome::Failed,
            Script::InspectPresent => InspectOutcome::Observed(
                TargetObservation::Present(
                    TargetIdentity("existing".to_owned()),
                    Fingerprint("existing-fingerprint".to_owned()),
                ),
                LeaseObservation::None,
            ),
            _ => InspectOutcome::Observed(TargetObservation::Absent, LeaseObservation::None),
        }
    }

    fn publish(
        &mut self,
        _attempt: &nekooffice_storage::AttemptId,
        staged: Staged,
        _guard: &PublishGuard,
    ) -> PublishOutcome {
        self.record(staged.attempt());
        match self.script {
            Script::PublishTargetChanged => PublishOutcome::Refused(RefusalReason::TargetChanged),
            Script::PublishUnsafeReplace => PublishOutcome::Refused(RefusalReason::UnsafeReplace),
            Script::PublishUnknown => PublishOutcome::Unknown,
            Script::CancelAfterPublish => {
                self.cancel.cancel();
                PublishOutcome::Published
            }
            _ => PublishOutcome::Published,
        }
    }

    fn sync_after_publish(&mut self, _attempt: &nekooffice_storage::AttemptId) -> SyncOutcome {
        SyncOutcome::Confirmed
    }

    fn read_back(&mut self, _attempt: &nekooffice_storage::AttemptId) -> ReadBackOutcome {
        ReadBackOutcome::Observed(TargetObservation::Present(
            TargetIdentity("published".to_owned()),
            Fingerprint("scripted-fingerprint".to_owned()),
        ))
    }

    fn discard(&mut self, _attempt: &nekooffice_storage::AttemptId, _staged: Staged) {}
}

#[test]
fn commit_machine_outcomes_map_to_every_finite_port_outcome() {
    let fixture = Fixture::new("mapping");
    let path = fixture.dir("base").join("unused.md");
    let request = request_for(&path, b"copy".to_vec(), 42);
    let cases = [
        (Script::Commit, Outcome::Created),
        (Script::InspectPresent, Outcome::TargetExists),
        (Script::InspectFailed, Outcome::TargetConflict),
        (Script::PublishTargetChanged, Outcome::TargetConflict),
        (Script::PublishUnsafeReplace, Outcome::TargetConflict),
        (Script::StageFailed, Outcome::Failed),
        (Script::PublishUnknown, Outcome::Unconfirmed),
        (Script::CancelAfterStage, Outcome::Cancelled),
        (Script::CancelAfterPublish, Outcome::Unconfirmed),
    ];
    for (script, expected) in cases {
        let cancel = CancelFlag::new();
        let (mut fake, seen) = ScriptedPort::new(script, cancel.clone());
        let outcome = commit_with_port(&request, &mut fake, &cancel);
        assert_eq!(outcome, expected, "{script:?}");
        let seen = seen.lock().expect("seen lock");
        assert!(!seen.is_empty(), "{script:?}");
        assert!(
            seen.iter()
                .all(|attempt| attempt == "linux-selected-file-copy:42"),
            "{script:?} attempt ids: {seen:?}"
        );
    }
}

#[test]
fn pre_cancelled_request_maps_to_cancelled_without_publishing() {
    let fixture = Fixture::new("pre-cancel");
    let path = fixture.dir("base").join("unused.md");
    let request = request_for(&path, b"copy".to_vec(), 7);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let (mut fake, seen) = ScriptedPort::new(Script::Commit, cancel.clone());
    assert_eq!(
        commit_with_port(&request, &mut fake, &cancel),
        Outcome::Cancelled
    );
    assert!(
        seen.lock().expect("seen lock").is_empty(),
        "pre-cancelled attempt must not reach the port"
    );
}

#[test]
fn baseline_commit_requires_confirmed_observation_and_uses_create_attempt_prefix() {
    let fixture = Fixture::new("baseline-mapping");
    let path = fixture.dir("base").join("unused.md");
    let request = request_for(&path, b"copy".to_vec(), 42);

    let cancel = CancelFlag::new();
    let (fake, seen) = ScriptedPort::new(Script::Commit, cancel.clone());
    let mut fake = fake.with_observation(Some((
        TargetIdentity("linux:identity".to_owned()),
        Fingerprint("content".to_owned()),
    )));
    let creation = commit_with_port_with_baseline(&request, &mut fake, &cancel);
    let baseline = creation
        .created_baseline()
        .expect("confirmed observation must produce a baseline");
    assert_eq!(
        baseline.identity(),
        &TargetIdentity("linux:identity".to_owned())
    );
    assert_eq!(baseline.content(), &Fingerprint("content".to_owned()));
    assert_eq!(creation.not_created_outcome(), None);
    let seen = seen.lock().expect("seen lock");
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|attempt| attempt == "linux-selected-file-create:42"),
        "{seen:?}"
    );

    let cancel = CancelFlag::new();
    let (mut fake, seen) = ScriptedPort::new(Script::Commit, cancel.clone());
    let creation = commit_with_port_with_baseline(&request, &mut fake, &cancel);
    assert_eq!(creation.created_baseline(), None);
    assert_eq!(
        creation.not_created_outcome(),
        Some(Outcome::Unconfirmed),
        "committed without confirmed observation is never Created"
    );
    let seen = seen.lock().expect("seen lock");
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|attempt| attempt == "linux-selected-file-create:42"),
        "observation take must receive the create attempt id: {seen:?}"
    );

    let cancel = CancelFlag::new();
    let (fake, _) = ScriptedPort::new(Script::StageFailed, cancel.clone());
    let mut fake = fake.with_observation(Some((
        TargetIdentity("linux:identity".to_owned()),
        Fingerprint("content".to_owned()),
    )));
    let creation = commit_with_port_with_baseline(&request, &mut fake, &cancel);
    assert_eq!(creation.created_baseline(), None);
    assert_eq!(creation.not_created_outcome(), Some(Outcome::Failed));
}
