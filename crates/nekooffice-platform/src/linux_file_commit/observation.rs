//! Confirmed observations from successful create-only read-backs.
//!
//! Only the exact dev/ino/fingerprint read-back after sync confirmation may
//! produce a baseline. The observation is consumed once and never re-reads or
//! reopens the path.

use std::collections::HashMap;

use nekooffice_storage::{AttemptId, Fingerprint, TargetIdentity};

use super::LinuxFileCommitPort;

#[derive(Default)]
pub(crate) struct ConfirmedObservations {
    entries: HashMap<AttemptId, (TargetIdentity, Fingerprint)>,
}

impl ConfirmedObservations {
    pub(crate) fn record(
        &mut self,
        attempt: &AttemptId,
        identity: TargetIdentity,
        fingerprint: Fingerprint,
    ) {
        self.entries
            .insert(attempt.clone(), (identity, fingerprint));
    }

    pub(crate) fn take(&mut self, attempt: &AttemptId) -> Option<(TargetIdentity, Fingerprint)> {
        self.entries.remove(attempt)
    }
}

impl LinuxFileCommitPort {
    pub(crate) fn take_committed_observation(
        &mut self,
        attempt: &AttemptId,
    ) -> Option<(TargetIdentity, Fingerprint)> {
        self.committed_observations.take(attempt)
    }
}

/// Internal seam for the selected-file baseline commit mapping and tests.
pub(crate) trait CommittedObservationSource {
    fn take_committed_observation(
        &mut self,
        attempt: &AttemptId,
    ) -> Option<(TargetIdentity, Fingerprint)>;
}

impl CommittedObservationSource for LinuxFileCommitPort {
    fn take_committed_observation(
        &mut self,
        attempt: &AttemptId,
    ) -> Option<(TargetIdentity, Fingerprint)> {
        LinuxFileCommitPort::take_committed_observation(self, attempt)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use nekooffice_storage::{
        AttemptId, Baseline, Candidate, CommitAttempt, CommitOutcome, CommitRequest,
    };

    use super::super::HookPoint;
    use super::*;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(label: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/src-tauri/target/nko-platform-unit");
            fs::create_dir_all(&root).expect("unit target");
            let path = root.join(format!(
                "observation-{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock")
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&path).expect("fixture dir");
            Self(path)
        }

        fn dir(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn open_port(dir: &Path, name: &str) -> LinuxFileCommitPort {
        let handle = File::open(dir).expect("open dir");
        LinuxFileCommitPort::from_directory(handle, name).expect("bind port")
    }

    fn run(port: &mut LinuxFileCommitPort, id: &str, bytes: &[u8]) -> CommitAttempt {
        CommitAttempt::execute(
            CommitRequest {
                attempt: AttemptId(id.to_owned()),
                baseline: Baseline::Absent,
                lease: None,
                candidate: Candidate(bytes.to_vec()),
            },
            port,
            || false,
        )
    }

    #[test]
    fn observation_is_recorded_only_after_confirmed_read_back_and_taken_once() {
        let fixture = Fixture::new("once");
        let mut port = open_port(fixture.dir(), "note.md");
        let attempt = run(&mut port, "attempt-1", b"hello\n");
        assert!(matches!(
            attempt.outcome(),
            Some(CommitOutcome::Committed(_))
        ));
        let id = AttemptId("attempt-1".to_owned());

        let first = port.take_committed_observation(&id).expect("observation");
        assert!(!first.0.0.is_empty());
        assert!(!first.1.0.is_empty());
        assert_eq!(port.take_committed_observation(&id), None);
        assert_eq!(
            port.take_committed_observation(&AttemptId("other".to_owned())),
            None
        );

        // A failed attempt (existing target under Absent baseline) records none.
        let mut port = open_port(fixture.dir(), "note.md");
        let failed = run(&mut port, "attempt-2", b"other\n");
        assert!(!matches!(
            failed.outcome(),
            Some(CommitOutcome::Committed(_))
        ));
        assert_eq!(
            port.take_committed_observation(&AttemptId("attempt-2".to_owned())),
            None
        );
        assert_eq!(
            port.take_committed_observation(&AttemptId("attempt-1".to_owned())),
            None,
            "observations are scoped to this port's successful attempts"
        );
    }

    #[test]
    fn reconcile_publish_unknown_and_sync_failure_do_not_record_observations() {
        let fixture = Fixture::new("reconcile-publish");
        let target = fixture.dir().join("note.md");
        let mut port = open_port(fixture.dir(), "note.md");
        let path = target.clone();
        let mut fired = false;
        port.hook = Some(Box::new(move |point, _| {
            if point == HookPoint::AfterPublishLink && !fired {
                fired = true;
                fs::write(&path, b"tampered after link\n").expect("tamper");
            }
        }));
        let attempt = run(&mut port, "reconcile-publish", b"hello\n");
        assert!(matches!(
            attempt.outcome(),
            Some(CommitOutcome::Reconcile(_))
        ));
        assert_eq!(
            port.take_committed_observation(&AttemptId("reconcile-publish".to_owned())),
            None
        );

        let fixture = Fixture::new("reconcile-sync");
        let target = fixture.dir().join("note.md");
        let mut port = open_port(fixture.dir(), "note.md");
        let path = target.clone();
        let mut hashes = 0u32;
        port.hook = Some(Box::new(move |point, _| {
            if point == HookPoint::AfterTargetHash {
                hashes += 1;
                if hashes == 2 {
                    fs::rename(&path, path.with_extension("old")).expect("move target");
                    fs::write(&path, b"hello\n").expect("same bytes new inode");
                }
            }
        }));
        let attempt = run(&mut port, "reconcile-sync", b"hello\n");
        match attempt.outcome() {
            Some(CommitOutcome::Reconcile(ticket)) => assert_eq!(
                ticket.cause(),
                nekooffice_storage::ReconcileCause::SyncFailed
            ),
            other => panic!("expected Reconcile(SyncFailed), got {other:?}"),
        }
        assert_eq!(
            port.take_committed_observation(&AttemptId("reconcile-sync".to_owned())),
            None
        );
    }
}
