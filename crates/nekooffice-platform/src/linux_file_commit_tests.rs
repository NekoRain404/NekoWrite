use super::*;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitCommand, CommitEvent, CommitEventKind,
    CommitOutcome, CommitPort, CommitRequest, EventDisposition, Fingerprint, LeaseId, PublishGuard,
    PublishOutcome, ReadBackOutcome, ReconcileCause, ReconcileStep, ReconcileVerdict,
    RefusalReason, StageOutcome, Staged,
};
use rustix::fs::{CWD, mkfifoat};

const HELLO: &[u8] = b"hello linux commit\n";
const HELLO_FINGERPRINT: &str = "acfb9a183ad896169b4f905db3c46e614a55ed6431274a4db08e4719ecca41f5";
const ORIGINAL: &[u8] = b"original bytes\n";

static NEXT_UNIT: AtomicU64 = AtomicU64::new(0);

struct UnitDir(PathBuf);

impl UnitDir {
    fn new(label: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko-platform-unit");
        fs::create_dir_all(&root).expect("create unit target root");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let serial = NEXT_UNIT.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!("{label}-{}-{nanos}-{serial}", std::process::id()));
        fs::create_dir(&path).expect("create unit fixture");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for UnitDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open_port(dir: &Path, name: &str) -> LinuxFileCommitPort {
    let handle = File::open(dir).expect("open authorized directory handle");
    LinuxFileCommitPort::from_directory(handle, name).expect("bind port")
}

fn entry_names(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir)
        .expect("read unit dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn request(
    attempt: &str,
    baseline: Baseline,
    lease: Option<LeaseId>,
    bytes: &[u8],
) -> CommitRequest {
    CommitRequest {
        attempt: AttemptId(attempt.to_owned()),
        baseline,
        lease,
        candidate: Candidate(bytes.to_vec()),
    }
}

fn execute_command(
    port: &mut LinuxFileCommitPort,
    attempt: &mut CommitAttempt,
    command: CommitCommand,
) {
    let id = attempt.attempt_id().clone();
    let kind = match command {
        CommitCommand::Stage { candidate } => CommitEventKind::Stage(port.stage(&id, &candidate)),
        CommitCommand::Inspect => CommitEventKind::Inspect(port.inspect(&id)),
        CommitCommand::Publish { staged, guard } => {
            CommitEventKind::Publish(port.publish(&id, staged, &guard))
        }
        CommitCommand::Sync => CommitEventKind::Sync(port.sync_after_publish(&id)),
        CommitCommand::ReadBack => CommitEventKind::ReadBack(port.read_back(&id)),
        CommitCommand::Discard { staged } => {
            port.discard(&id, staged);
            return;
        }
    };
    assert_eq!(
        attempt.apply(CommitEvent { attempt: id, kind }),
        EventDisposition::Applied
    );
}

fn run_attempt(
    port: &mut LinuxFileCommitPort,
    attempt: &mut CommitAttempt,
    mut before: impl FnMut(&CommitCommand),
) {
    while let Some(command) = attempt.next_command() {
        before(&command);
        execute_command(port, attempt, command);
    }
}

fn take_publish(
    port: &mut LinuxFileCommitPort,
    attempt: &mut CommitAttempt,
) -> (Staged, PublishGuard) {
    loop {
        let Some(command) = attempt.next_command() else {
            panic!("attempt ended before publish: {:?}", attempt.outcome());
        };
        match command {
            CommitCommand::Publish { staged, guard } => return (staged, guard),
            other => execute_command(port, attempt, other),
        }
    }
}

fn assert_not_published(attempt: &CommitAttempt, expected: RefusalReason) {
    match attempt.outcome() {
        Some(CommitOutcome::NotPublished(reason)) => assert_eq!(*reason, expected),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn committed_fingerprint(attempt: &CommitAttempt) -> Fingerprint {
    match attempt.outcome() {
        Some(CommitOutcome::Committed(fingerprint)) => fingerprint.clone(),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn stage_failure_after_temp_create_cleans_only_own_temp() {
    let dir = UnitDir::new("stage-failure");
    let keep = dir.join("keep.txt");
    fs::write(&keep, b"other\n").expect("write unrelated file");
    let mut port = open_port(dir.path(), "note.md");
    port.fail_stage_after_create = true;
    let attempt = AttemptId("unit-stage-fail".into());

    let outcome = port.stage(&attempt, &Candidate(b"candidate\n".to_vec()));

    assert!(matches!(
        outcome,
        StageOutcome::Failed(RefusalReason::PersistenceFailed)
    ));
    assert!(!dir.join("note.md").exists());
    assert_eq!(entry_names(dir.path()), vec!["keep.txt"]);
    assert_eq!(fs::read(&keep).expect("read unrelated file"), b"other\n");
}

#[test]
fn hash_during_target_replacement_is_not_reported() {
    let dir = UnitDir::new("hash-replace");
    let target = dir.join("note.md");
    fs::write(&target, ORIGINAL).expect("write target");
    let mut port = open_port(dir.path(), "note.md");
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::AfterTargetHash && !fired {
            fired = true;
            fs::rename(&path, path.with_extension("old")).expect("move target");
            fs::write(&path, b"replacement bytes\n").expect("replace target inode");
        }
    }));

    let outcome = port.read_back(&AttemptId("probe".into()));

    assert_eq!(
        outcome,
        ReadBackOutcome::Failed,
        "stale fd snapshot must not be reported after path replacement"
    );
}

#[test]
fn hash_during_same_inode_rewrite_is_not_reported() {
    let dir = UnitDir::new("hash-same-inode");
    let target = dir.join("note.md");
    fs::write(&target, ORIGINAL).expect("write target");
    let mut port = open_port(dir.path(), "note.md");
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::AfterTargetHash && !fired {
            fired = true;
            fs::write(&path, b"tampered bytes\n").expect("rewrite target in place");
        }
    }));

    let outcome = port.read_back(&AttemptId("probe".into()));

    assert_eq!(
        outcome,
        ReadBackOutcome::Failed,
        "metadata change during hash must not return the old snapshot"
    );
}

#[test]
fn hash_during_sync_replacement_cannot_commit() {
    let dir = UnitDir::new("sync-hash-replace");
    let target = dir.join("note.md");
    let mut port = open_port(dir.path(), "note.md");
    let mut attempt =
        CommitAttempt::begin(request("attempt-sync-race", Baseline::Absent, None, HELLO));
    let path = target.clone();
    let mut installed = false;
    while let Some(command) = attempt.next_command() {
        if matches!(command, CommitCommand::Sync) && !installed {
            let path = path.clone();
            let mut fired = false;
            port.hook = Some(Box::new(move |point, _fd| {
                if point == HookPoint::AfterTargetHash && !fired {
                    fired = true;
                    fs::rename(&path, path.with_extension("old")).expect("move target");
                    fs::write(&path, HELLO).expect("new inode with candidate bytes");
                }
            }));
            installed = true;
        }
        execute_command(&mut port, &mut attempt, command);
    }

    assert!(installed, "sync command was never reached");
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => {
            assert_eq!(ticket.cause(), ReconcileCause::SyncFailed)
        }
        other => panic!("expected Reconcile(SyncFailed), got {other:?}"),
    }
    let id = AttemptId("attempt-sync-race".into());
    assert_eq!(port.records.len(), 1);
    assert_eq!(
        attempt.observe_reconciliation(&id, port.read_back(&id)),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert!(port.records.is_empty());
}

#[test]
fn hash_during_stage_is_not_persisted() {
    let dir = UnitDir::new("stage-hash-mutate");
    let mut port = open_port(dir.path(), "note.md");
    let mut fired = false;
    port.hook = Some(Box::new(move |point, fd| {
        if point == HookPoint::AfterStageHash && !fired {
            fired = true;
            let mut file = OpenOptions::new()
                .write(true)
                .open(format!("/proc/self/fd/{fd}"))
                .expect("open staged fd");
            file.seek(SeekFrom::End(0)).expect("seek staged fd");
            file.write_all(b"evil").expect("mutate staged inode");
        }
    }));

    let outcome = port.stage(
        &AttemptId("stage-hash-mutate".into()),
        &Candidate(HELLO.to_vec()),
    );

    assert!(
        matches!(outcome, StageOutcome::Failed(_)),
        "mutated staged inode must not be reported as Persisted"
    );
    assert!(entry_names(dir.path()).is_empty());
}

#[test]
fn same_inode_temp_mutation_after_stage_cannot_publish() {
    let dir = UnitDir::new("same-inode-publish");
    let mut port = open_port(dir.path(), "note.md");
    let mut attempt =
        CommitAttempt::begin(request("attempt-same-inode", Baseline::Absent, None, HELLO));
    let (staged, guard) = take_publish(&mut port, &mut attempt);
    let id = AttemptId("attempt-same-inode".into());
    {
        let record = port.records.get(&id).expect("staged record");
        let mut file = record
            .file
            .as_ref()
            .expect("anonymous staged fd")
            .try_clone()
            .expect("clone staged fd");
        file.set_len(0).expect("truncate staged inode");
        file.seek(SeekFrom::Start(0)).expect("seek staged inode");
        file.write_all(b"evil bytes\n")
            .expect("rewrite staged inode");
        file.sync_all().expect("sync staged inode");
    }

    let outcome = port.publish(&id, staged, &guard);

    assert_eq!(
        outcome,
        PublishOutcome::Refused(RefusalReason::CandidateRejected)
    );
    assert_eq!(
        attempt.apply(CommitEvent {
            attempt: id.clone(),
            kind: CommitEventKind::Publish(outcome),
        }),
        EventDisposition::Applied
    );
    assert_not_published(&attempt, RefusalReason::CandidateRejected);
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(dir.path()).is_empty());
}

#[test]
fn fifo_replacement_during_open_does_not_hang() {
    let dir = UnitDir::new("fifo-replace");
    let target = dir.join("note.md");
    fs::write(&target, ORIGINAL).expect("write target");
    let mut port = open_port(dir.path(), "note.md");
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::BeforeTargetOpen && !fired {
            fired = true;
            fs::remove_file(&path).expect("remove regular target");
            mkfifoat(CWD, &path, Mode::RUSR | Mode::WUSR).expect("create FIFO");
        }
    }));
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let outcome = port.read_back(&AttemptId("fifo-probe".into()));
        let _ = tx.send(outcome);
    });

    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(outcome) => {
            worker.join().expect("join read-back worker");
            assert_eq!(outcome, ReadBackOutcome::Failed);
        }
        Err(_) => {
            // Unblock the old blocking FIFO open so the failing test can exit.
            let _ = OpenOptions::new().write(true).open(&target);
            let _ = worker.join();
            panic!("read_back blocked after regular target was replaced by a FIFO");
        }
    }
}

#[test]
fn reserved_temp_prefix_target_name_commits() {
    let dir = UnitDir::new("temp-prefix");
    const NAME: &str = ".nko-commit-tmp-9e1a5133dca62b1e-0";
    let mut port = open_port(dir.path(), NAME);
    let mut attempt =
        CommitAttempt::begin(request("attempt-prefix", Baseline::Absent, None, HELLO));

    run_attempt(&mut port, &mut attempt, |_| {});

    assert_eq!(
        committed_fingerprint(&attempt),
        Fingerprint(HELLO_FINGERPRINT.into())
    );
    assert_eq!(fs::read(dir.join(NAME)).expect("read target"), HELLO);
    assert_eq!(entry_names(dir.path()), vec![NAME]);
}

#[test]
fn post_link_tamper_is_unknown_not_published() {
    let dir = UnitDir::new("post-link-unknown");
    let target = dir.join("note.md");
    let mut port = open_port(dir.path(), "note.md");
    let mut attempt =
        CommitAttempt::begin(request("attempt-post-link", Baseline::Absent, None, HELLO));
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::AfterPublishLink && !fired {
            fired = true;
            fs::write(&path, b"evil after link\n").expect("rewrite linked inode in place");
        }
    }));

    run_attempt(&mut port, &mut attempt, |_| {});

    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => {
            assert_eq!(ticket.cause(), ReconcileCause::PublishUnknown)
        }
        other => panic!("expected Reconcile(PublishUnknown), got {other:?}"),
    }
    assert_eq!(
        fs::read(&target).expect("read tampered target"),
        b"evil after link\n"
    );
}

#[test]
fn repeated_publish_after_published_is_unknown() {
    let dir = UnitDir::new("publish-reentry");
    let target = dir.join("note.md");
    let mut port = open_port(dir.path(), "note.md");
    let mut attempt =
        CommitAttempt::begin(request("attempt-reentry", Baseline::Absent, None, HELLO));
    let id = AttemptId("attempt-reentry".into());
    let (staged, guard) = take_publish(&mut port, &mut attempt);

    let published = port.publish(&id, staged, &guard);
    assert_eq!(published, PublishOutcome::Published);
    assert_eq!(port.publish_for(&id, &guard), PublishOutcome::Unknown);
    assert_eq!(fs::read(&target).expect("read target"), HELLO);
}

#[test]
fn repeated_publish_after_unknown_is_unknown() {
    let dir = UnitDir::new("publish-unknown-reentry");
    let target = dir.join("note.md");
    let mut port = open_port(dir.path(), "note.md");
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::AfterPublishLink && !fired {
            fired = true;
            fs::write(&path, b"evil after link\n").expect("rewrite linked inode in place");
        }
    }));
    let mut attempt = CommitAttempt::begin(request(
        "attempt-unknown-reentry",
        Baseline::Absent,
        None,
        HELLO,
    ));
    let id = AttemptId("attempt-unknown-reentry".into());
    let (staged, guard) = take_publish(&mut port, &mut attempt);

    let published = port.publish(&id, staged, &guard);
    assert_eq!(published, PublishOutcome::Unknown);
    assert_eq!(port.publish_for(&id, &guard), PublishOutcome::Unknown);
    assert_eq!(
        fs::read(&target).expect("read tampered target"),
        b"evil after link\n"
    );
}

#[test]
fn successful_attempts_do_not_accumulate_records_on_one_port() {
    let dir = UnitDir::new("record-lifecycle");
    let target = dir.join("note.md");
    let mut port = open_port(dir.path(), "note.md");
    for index in 0..4 {
        let id = format!("attempt-lifecycle-{index}");
        let mut attempt = CommitAttempt::begin(request(&id, Baseline::Absent, None, HELLO));
        run_attempt(&mut port, &mut attempt, |_| {});
        assert_eq!(
            committed_fingerprint(&attempt),
            Fingerprint(HELLO_FINGERPRINT.into())
        );
        assert!(
            port.records.is_empty(),
            "successful read-back must release the attempt record"
        );
        fs::remove_file(&target).expect("remove target between create-only commits");
    }
}

#[test]
fn unknown_record_releases_after_conclusive_observation_and_keeps_on_failed_readback() {
    let dir = UnitDir::new("unknown-lifecycle");
    let target = dir.join("note.md");
    let victim = dir.join("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let mut port = open_port(dir.path(), "note.md");
    let path = target.clone();
    let mut fired = false;
    port.hook = Some(Box::new(move |point, _fd| {
        if point == HookPoint::AfterPublishLink && !fired {
            fired = true;
            fs::write(&path, b"evil after link\n").expect("rewrite linked inode in place");
        }
    }));
    let mut attempt = CommitAttempt::begin(request(
        "attempt-unknown-life",
        Baseline::Absent,
        None,
        HELLO,
    ));
    let id = AttemptId("attempt-unknown-life".into());
    run_attempt(&mut port, &mut attempt, |_| {});
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => {
            assert_eq!(ticket.cause(), ReconcileCause::PublishUnknown)
        }
        other => panic!("expected Reconcile(PublishUnknown), got {other:?}"),
    }
    assert_eq!(port.records.len(), 1);

    fs::remove_file(&target).expect("remove tampered target");
    symlink(&victim, &target).expect("replace target with symlink");
    assert_eq!(port.read_back(&id), ReadBackOutcome::Failed);
    assert_eq!(
        port.records.len(),
        1,
        "failed read-back must keep the record for retry"
    );

    fs::remove_file(&target).expect("remove symlink");
    fs::write(&target, b"evil after link\n").expect("restore tampered regular target");
    assert_eq!(
        attempt.observe_reconciliation(&id, port.read_back(&id)),
        ReconcileStep::Decided(ReconcileVerdict::Diverged)
    );
    assert!(port.records.is_empty());
    assert_eq!(
        fs::read(&target).expect("read target"),
        b"evil after link\n"
    );
}

#[test]
fn cancel_before_sync_releases_published_record_on_conclusive_readback() {
    let dir = UnitDir::new("cancel-before-sync");
    let target = dir.join("note.md");
    let victim = dir.join("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let mut port = open_port(dir.path(), "note.md");
    let mut attempt = CommitAttempt::begin(request(
        "attempt-cancel-after-publish",
        Baseline::Absent,
        None,
        HELLO,
    ));
    let id = AttemptId("attempt-cancel-after-publish".into());
    let (staged, guard) = take_publish(&mut port, &mut attempt);

    let published = port.publish(&id, staged, &guard);
    assert_eq!(published, PublishOutcome::Published);
    assert_eq!(
        attempt.apply(CommitEvent {
            attempt: id.clone(),
            kind: CommitEventKind::Publish(published),
        }),
        EventDisposition::Applied
    );
    assert_eq!(
        attempt.apply(CommitEvent {
            attempt: id.clone(),
            kind: CommitEventKind::Cancel,
        }),
        EventDisposition::Applied
    );
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => {
            assert_eq!(ticket.cause(), ReconcileCause::CancelledAfterPublish)
        }
        other => panic!("expected Reconcile(CancelledAfterPublish), got {other:?}"),
    }
    assert_eq!(port.records.len(), 1);

    fs::remove_file(&target).expect("remove published target");
    symlink(&victim, &target).expect("replace target with symlink");
    assert_eq!(port.read_back(&id), ReadBackOutcome::Failed);
    assert_eq!(
        port.records.len(),
        1,
        "failed read-back must keep the published record retryable"
    );

    fs::remove_file(&target).expect("remove symlink");
    fs::write(&target, HELLO).expect("restore candidate target");
    let observed = port.read_back(&id);
    assert!(matches!(observed, ReadBackOutcome::Observed(_)));
    assert!(
        port.records.is_empty(),
        "conclusive read-back after cancel-before-sync must release the record"
    );
    assert_eq!(
        attempt.observe_reconciliation(&id, observed),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
    assert_eq!(fs::read(&target).expect("read target"), HELLO);
}
