use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_platform::LinuxFileCommitError::{DirectoryUnavailable, InvalidFileName};
use nekooffice_platform::{LinuxFileCommitError, LinuxFileCommitPort};
use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitCommand, CommitEvent, CommitEventKind,
    CommitOutcome, CommitPort, CommitRequest, EventDisposition, Fingerprint, InspectOutcome,
    LeaseId, LeaseObservation, PublishGuard, PublishOutcome, ReadBackOutcome, ReconcileCause,
    ReconcileStep::Decided, ReconcileStep::RetryRead, ReconcileTicket,
    ReconcileVerdict::CandidatePresent, ReconcileVerdict::Diverged, RefusalReason, StageOutcome,
    Staged, TargetObservation,
};

const HELLO: &[u8] = b"hello linux commit\n";
const HELLO_FINGERPRINT: &str = "acfb9a183ad896169b4f905db3c46e614a55ed6431274a4db08e4719ecca41f5";
const ORIGINAL: &[u8] = b"original bytes\n";
const B_FINGERPRINT: &str = "2ba2921e93e92fc6be0c7f617ef5087b5c6eac1cb0ad27efb9f31b3841adb5e7";
const ORIGINAL_FINGERPRINT: &str =
    "45c0b761a6c6640319e6cddeb492718532f70161ed9174c75ca7f1158c508b2f";

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    base: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&tmp).expect("create target tmpdir");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let base = tmp.join(format!(
            "nko-platform-{label}-{}-{nanos}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&base).expect("create fixture directory");
        Self { base }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.base.join(relative)
    }

    fn dir(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(&path).expect("create fixture subdirectory");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn entry_names(directory: &Path) -> Vec<String> {
    let mut names = fs::read_dir(directory)
        .expect("read fixture directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn bind_port(directory: &Path, name: &str) -> LinuxFileCommitPort {
    let handle = fs::File::open(directory).expect("open authorized directory handle");
    LinuxFileCommitPort::from_directory(handle, name).expect("bind port")
}

type BindResult = Result<LinuxFileCommitPort, LinuxFileCommitError>;

fn try_bind_port(dir: &Path, name: &str) -> BindResult {
    let handle = fs::File::open(dir).map_err(|_| DirectoryUnavailable)?;
    LinuxFileCommitPort::from_directory(handle, name)
}

fn request(id: &str, b: Baseline, l: Option<LeaseId>, bytes: &[u8]) -> CommitRequest {
    CommitRequest {
        attempt: AttemptId(id.to_owned()),
        baseline: b,
        lease: l,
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
    let disposition = attempt.apply(CommitEvent { attempt: id, kind });
    assert_eq!(
        disposition,
        EventDisposition::Applied,
        "unexpected event disposition"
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

fn absent_attempt(id: &str, bytes: &[u8]) -> CommitAttempt {
    CommitAttempt::begin(request(id, Baseline::Absent, None, bytes))
}

fn reconcile_ticket(attempt: &CommitAttempt) -> &ReconcileTicket {
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => ticket,
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn still_reconciling(attempt: &CommitAttempt) -> bool {
    matches!(attempt.outcome(), Some(CommitOutcome::Reconcile(_)))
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

fn assert_committed(attempt: &CommitAttempt) {
    assert_eq!(
        committed_fingerprint(attempt),
        Fingerprint(HELLO_FINGERPRINT.into())
    );
}

fn run_absent(port: &mut LinuxFileCommitPort, id: &str, bytes: &[u8]) -> CommitAttempt {
    CommitAttempt::execute(request(id, Baseline::Absent, None, bytes), port, || false)
}

#[test]
fn absent_baseline_commits_exact_bytes_and_cleans_temp() {
    let fixture = Fixture::new("absent-ok");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    let attempt = run_absent(&mut port, "attempt-ok", HELLO);

    assert_committed(&attempt);
    assert_eq!(fs::read(dir.join("note.md")).expect("read target"), HELLO);
    assert_eq!(entry_names(&dir), vec!["note.md"]);

    let probe = AttemptId("probe".into());
    let ReadBackOutcome::Observed(TargetObservation::Present(identity, fingerprint)) =
        port.read_back(&probe)
    else {
        panic!("read-back did not observe the committed target");
    };
    assert_eq!(fingerprint, Fingerprint(HELLO_FINGERPRINT.into()));
    assert!(!identity.0.is_empty());
}

#[test]
fn bind_rejects_bad_names_and_non_directory_handles() {
    let fixture = Fixture::new("open-bounds");
    let dir = fixture.dir("vault");
    let long_name = "x".repeat(256);
    for bad in ["", ".", "..", "a/b", "a\0b", long_name.as_str()] {
        assert!(matches!(try_bind_port(&dir, bad), Err(InvalidFileName)));
    }
    let missing = fixture.path("missing");
    assert!(matches!(
        try_bind_port(&missing, "note.md"),
        Err(DirectoryUnavailable)
    ));
    let file = fixture.path("plain-file");
    fs::write(&file, b"not a directory\n").expect("write plain file");
    assert!(matches!(
        try_bind_port(&file, "note.md"),
        Err(DirectoryUnavailable)
    ));
    let link = fixture.path("vault-link");
    symlink(&dir, &link).expect("create directory symlink");
    assert!(try_bind_port(&link, "note.md").is_ok());
    assert!(try_bind_port(&dir, "报告 中文.md").is_ok());
}

#[test]
fn unwritable_parent_fails_stage_without_leaving_temp() {
    let fixture = Fixture::new("unwritable");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).expect("make dir read-only");
    let attempt = run_absent(&mut port, "attempt-readonly", b"should not be written\n");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).expect("restore dir mode");

    assert_not_published(&attempt, RefusalReason::PersistenceFailed);
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(&dir).is_empty());
}

#[test]
fn existing_target_with_absent_baseline_refuses_already_exists() {
    let fixture = Fixture::new("preexisting");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    fs::write(&target, b"third party bytes\n").expect("write pre-existing target");
    let mut port = bind_port(&dir, "note.md");
    let attempt = run_absent(&mut port, "attempt-existing", HELLO);

    assert_not_published(&attempt, RefusalReason::AlreadyExists);
    assert_eq!(
        fs::read(&target).expect("read target"),
        b"third party bytes\n"
    );
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn third_party_create_after_inspect_is_refused_without_overwrite() {
    let fixture = Fixture::new("race-create");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-race", HELLO);
    let mut injected = false;

    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !injected {
            fs::write(&target, b"intruder\n").expect("third party creates target");
            injected = true;
        }
    });

    assert!(injected, "publish command was never reached");
    assert_not_published(&attempt, RefusalReason::AlreadyExists);
    assert_eq!(
        fs::read(&target).expect("read third-party target"),
        b"intruder\n"
    );
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn third_party_symlink_after_inspect_is_refused_without_following() {
    let fixture = Fixture::new("race-symlink");
    let dir = fixture.dir("vault");
    let victim = fixture.path("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let target = dir.join("note.md");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-symlink-race", HELLO);
    let mut injected = false;

    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !injected {
            symlink(&victim, &target).expect("third party creates symlink");
            injected = true;
        }
    });

    assert!(injected, "publish command was never reached");
    assert_not_published(&attempt, RefusalReason::AlreadyExists);
    assert!(
        fs::symlink_metadata(&target)
            .expect("target metadata")
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&victim).expect("read victim"), b"victim\n");
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn anonymous_stage_leaves_no_named_temp_or_sweeps_foreign_entry() {
    let fixture = Fixture::new("anonymous-temp");
    let dir = fixture.dir("vault");
    let foreign = dir.join("foreign.txt");
    fs::write(&foreign, b"foreign\n").expect("write foreign entry");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-anonymous", HELLO);
    let mut checked = false;

    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !checked {
            assert_eq!(
                entry_names(&dir),
                vec!["foreign.txt"],
                "anonymous staging must not create a named temp"
            );
            checked = true;
        }
    });

    assert!(checked, "publish command was never reached");
    assert_committed(&attempt);
    assert_eq!(fs::read(&foreign).expect("read foreign"), b"foreign\n");
    assert_eq!(entry_names(&dir), vec!["foreign.txt", "note.md"]);
}

#[test]
fn existing_baseline_refuses_unsafe_replace_and_keeps_original() {
    let fixture = Fixture::new("existing-baseline");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    fs::write(&target, ORIGINAL).expect("write original");
    let mut port = bind_port(&dir, "note.md");
    let probe = AttemptId("probe".into());
    let InspectOutcome::Observed(
        TargetObservation::Present(identity, fingerprint),
        LeaseObservation::None,
    ) = port.inspect(&probe)
    else {
        panic!("inspect did not observe original target");
    };
    assert_eq!(fingerprint, Fingerprint(ORIGINAL_FINGERPRINT.into()));
    assert!(!identity.0.is_empty());

    let baseline = Baseline::Existing(identity, fingerprint);
    let attempt = CommitAttempt::execute(
        request("attempt-replace", baseline, None, b"replacement bytes\n"),
        &mut port,
        || false,
    );

    assert_not_published(&attempt, RefusalReason::UnsafeReplace);
    assert_eq!(fs::read(&target).expect("read original"), ORIGINAL);
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn symlink_and_directory_targets_fail_closed() {
    let fixture = Fixture::new("target-kinds");
    let dir = fixture.dir("vault");
    let victim = fixture.path("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let symlink_target = dir.join("note.md");
    symlink(&victim, &symlink_target).expect("create target symlink");
    let mut port = bind_port(&dir, "note.md");
    let attempt = run_absent(&mut port, "attempt-symlink-target", HELLO);
    assert_not_published(&attempt, RefusalReason::TargetUnreadable);
    assert!(
        fs::symlink_metadata(&symlink_target)
            .expect("target metadata")
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&victim).expect("read victim"), b"victim\n");
    assert_eq!(entry_names(&dir), vec!["note.md"]);
    assert_eq!(
        port.read_back(&AttemptId("probe".into())),
        ReadBackOutcome::Failed
    );

    let dir_target = dir.join("note.md");
    fs::remove_file(&dir_target).expect("remove symlink");
    fs::create_dir(&dir_target).expect("create directory target");
    let attempt = run_absent(&mut port, "attempt-dir-target", HELLO);
    assert_not_published(&attempt, RefusalReason::TargetUnreadable);
    assert!(dir_target.is_dir());
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn authorized_directory_replacement_does_not_redirect_commit() {
    let fixture = Fixture::new("dir-replace");
    let authorized = fixture.dir("vault");
    let original = fixture.path("vault-original");
    let mut port = bind_port(&authorized, "note.md");
    let mut attempt = absent_attempt("attempt-dir-replace", HELLO);
    let mut swapped = false;
    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !swapped {
            fs::rename(&authorized, &original).expect("move authorized dir");
            fs::create_dir(&authorized).expect("create replacement dir");
            swapped = true;
        }
    });
    assert!(swapped, "publish command was never reached");
    assert_committed(&attempt);
    assert_eq!(
        fs::read(original.join("note.md")).expect("read target"),
        HELLO
    );
    assert!(entry_names(&authorized).is_empty());
}

#[test]
fn parent_replacement_does_not_redirect_commit() {
    let fixture = Fixture::new("parent-replace");
    let parent = fixture.dir("work");
    let authorized = fixture.dir("work/vault");
    let old_parent = fixture.path("work-old");
    let mut port = bind_port(&authorized, "note.md");
    let mut attempt = absent_attempt("attempt-parent", HELLO);
    let mut swapped = false;
    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !swapped {
            fs::rename(&parent, &old_parent).expect("move parent");
            fs::create_dir(&parent).expect("create replacement parent");
            fs::create_dir(parent.join("vault")).expect("create decoy vault");
            swapped = true;
        }
    });
    assert!(swapped, "publish command was never reached");
    assert_committed(&attempt);
    assert_eq!(
        fs::read(old_parent.join("vault/note.md")).expect("read target"),
        HELLO
    );
    assert!(entry_names(&authorized).is_empty());
}

#[test]
fn directory_symlink_replacement_does_not_redirect_commit() {
    let fixture = Fixture::new("dir-symlink-replace");
    let authorized = fixture.dir("vault");
    let original = fixture.path("vault-original");
    let decoy = fixture.dir("decoy");
    let mut port = bind_port(&authorized, "note.md");
    let mut attempt = absent_attempt("attempt-dir-symlink", HELLO);
    let mut swapped = false;
    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !swapped {
            fs::rename(&authorized, &original).expect("move authorized dir");
            symlink(&decoy, &authorized).expect("replace authorized dir with symlink");
            swapped = true;
        }
    });
    assert!(swapped, "publish command was never reached");
    assert_committed(&attempt);
    assert_eq!(
        fs::read(original.join("note.md")).expect("read target"),
        HELLO
    );
    assert!(entry_names(&decoy).is_empty());
    assert!(
        fs::symlink_metadata(&authorized)
            .expect("replacement metadata")
            .file_type()
            .is_symlink()
    );
}

#[test]
fn parent_symlink_aliasing_does_not_redirect_commit() {
    let fixture = Fixture::new("parent-symlink-alias");
    let parent = fixture.dir("work");
    let authorized = fixture.dir("work/vault");
    let old_parent = fixture.path("work-old");
    let mut port = bind_port(&authorized, "note.md");
    let mut attempt = absent_attempt("attempt-parent-alias", HELLO);
    let mut swapped = false;
    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Publish { .. }) && !swapped {
            fs::rename(&parent, &old_parent).expect("move parent");
            symlink(&old_parent, &parent).expect("replace parent with symlink");
            swapped = true;
        }
    });
    assert!(swapped, "publish command was never reached");
    assert_committed(&attempt);
    assert_eq!(
        fs::read(old_parent.join("vault/note.md")).expect("read target"),
        HELLO
    );
    assert!(
        fs::symlink_metadata(&parent)
            .expect("parent metadata")
            .file_type()
            .is_symlink()
    );
}

#[test]
fn lease_requirement_fails_closed_without_provider() {
    let fixture = Fixture::new("lease");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    let lease = Some(LeaseId("lease-1".into()));
    let attempt = CommitAttempt::execute(
        request("attempt-lease", Baseline::Absent, lease, HELLO),
        &mut port,
        || false,
    );

    assert_not_published(&attempt, RefusalReason::LeaseLost);
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(&dir).is_empty());
    let probe = AttemptId("probe".into());
    assert!(matches!(
        port.inspect(&probe),
        InspectOutcome::Observed(_, LeaseObservation::None)
    ));
}

#[test]
fn cancelled_stage_discards_only_its_temp() {
    let fixture = Fixture::new("cancel-stage");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-cancel", HELLO);
    let id = attempt.attempt_id().clone();

    let Some(CommitCommand::Stage { candidate }) = attempt.next_command() else {
        panic!("first command must stage");
    };
    let StageOutcome::Persisted(_) = port.stage(&id, &candidate) else {
        panic!("stage must persist");
    };
    assert!(
        entry_names(&dir).is_empty(),
        "anonymous staged temp has no directory entry"
    );

    assert_eq!(
        attempt.apply(CommitEvent {
            attempt: id.clone(),
            kind: CommitEventKind::Cancel,
        }),
        EventDisposition::Applied
    );
    assert_eq!(
        attempt.apply(CommitEvent {
            attempt: id.clone(),
            kind: CommitEventKind::Stage(StageOutcome::Persisted(Fingerprint(
                HELLO_FINGERPRINT.into()
            ))),
        }),
        EventDisposition::Applied
    );
    let Some(CommitCommand::Discard { staged }) = attempt.next_command() else {
        panic!("cancel must request discard");
    };
    port.discard(&id, staged);

    assert_not_published(&attempt, RefusalReason::Cancelled);
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(&dir).is_empty());
}

#[test]
fn wrong_attempt_staged_handle_does_not_touch_other_attempt() {
    let fixture = Fixture::new("wrong-attempt");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    let attempt_a = AttemptId("attempt-a".into());
    let StageOutcome::Persisted(_) = port.stage(&attempt_a, &Candidate(b"attempt a\n".to_vec()))
    else {
        panic!("stage A must persist");
    };
    let mut attempt_c = absent_attempt("attempt-c", HELLO);
    let (staged_c, guard_c) = take_publish(&mut port, &mut attempt_c);
    assert!(
        entry_names(&dir).is_empty(),
        "anonymous staged attempts create no directory entries"
    );

    let outcome = port.publish(&attempt_a, staged_c, &guard_c);

    assert_eq!(
        outcome,
        PublishOutcome::Refused(RefusalReason::CandidateRejected)
    );
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(&dir).is_empty());
}

#[test]
fn committed_attempt_is_not_polluted_by_stale_or_late_attempt() {
    let fixture = Fixture::new("stale-attempt");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    let mut port = bind_port(&dir, "note.md");

    let mut attempt_a =
        CommitAttempt::begin(request("attempt-a", Baseline::Absent, None, b"attempt a\n"));
    let (staged_a, guard_a) = take_publish(&mut port, &mut attempt_a);

    let mut attempt_b = run_absent(&mut port, "attempt-b", b"attempt b\n");
    assert_eq!(
        committed_fingerprint(&attempt_b),
        Fingerprint(B_FINGERPRINT.into())
    );
    assert_eq!(fs::read(&target).expect("read B target"), b"attempt b\n");

    assert_eq!(
        attempt_b.apply(CommitEvent {
            attempt: AttemptId("attempt-a".into()),
            kind: CommitEventKind::Cancel,
        }),
        EventDisposition::IgnoredWrongAttempt
    );
    assert_eq!(
        committed_fingerprint(&attempt_b),
        Fingerprint(B_FINGERPRINT.into())
    );

    let outcome = port.publish(&AttemptId("attempt-a".into()), staged_a, &guard_a);
    assert_eq!(
        outcome,
        PublishOutcome::Refused(RefusalReason::AlreadyExists)
    );
    assert_eq!(
        attempt_a.apply(CommitEvent {
            attempt: AttemptId("attempt-a".into()),
            kind: CommitEventKind::Publish(outcome),
        }),
        EventDisposition::Applied
    );
    assert_not_published(&attempt_a, RefusalReason::AlreadyExists);
    assert!(attempt_a.next_command().is_none());

    let _ = port.read_back(&AttemptId("attempt-a".into()));
    assert_eq!(fs::read(&target).expect("read B target"), b"attempt b\n");
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn post_publish_sync_failure_reconciles_without_overwrite() {
    let fixture = Fixture::new("sync-fail");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-sync", HELLO);
    let mut tampered = false;

    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::Sync) && !tampered {
            fs::remove_file(&target).expect("remove published target");
            fs::write(&target, b"intruder\n").expect("third party replaces target");
            tampered = true;
        }
    });

    assert!(tampered, "sync command was never reached");
    let id = AttemptId("attempt-sync".into());
    let ticket = reconcile_ticket(&attempt);
    assert_eq!(ticket.attempt(), &id);
    assert_eq!(ticket.cause(), ReconcileCause::SyncFailed);
    assert_eq!(ticket.candidate(), &Fingerprint(HELLO_FINGERPRINT.into()));
    assert!(ticket.verdict().is_none());
    assert_eq!(attempt.reconcile_once(&mut port), Decided(Diverged));
    assert!(still_reconciling(&attempt));
    assert!(attempt.next_command().is_none());
    assert_eq!(
        fs::read(&target).expect("read intruder target"),
        b"intruder\n"
    );
    assert_eq!(entry_names(&dir), vec!["note.md"]);
}

#[test]
fn post_publish_readback_failure_reconciles_and_never_republishes() {
    let fixture = Fixture::new("readback-fail");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    let victim = fixture.path("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-readback", HELLO);
    let mut swapped = false;

    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::ReadBack) && !swapped {
            fs::remove_file(&target).expect("remove published target");
            symlink(&victim, &target).expect("replace target with symlink");
            swapped = true;
        }
    });

    assert!(swapped, "read-back command was never reached");
    let id = AttemptId("attempt-readback".into());
    let ticket = reconcile_ticket(&attempt);
    assert_eq!(ticket.attempt(), &id);
    assert_eq!(ticket.cause(), ReconcileCause::ReadBackFailed);
    assert!(ticket.verdict().is_none());
    assert_eq!(attempt.reconcile_once(&mut port), RetryRead);
    assert!(
        fs::symlink_metadata(&target)
            .expect("target metadata")
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&victim).expect("read victim"), b"victim\n");
    assert!(attempt.next_command().is_none());

    fs::remove_file(&target).expect("remove symlink");
    fs::write(&target, HELLO).expect("external restore of candidate bytes");
    assert_eq!(attempt.reconcile_once(&mut port), Decided(CandidatePresent));
    assert!(still_reconciling(&attempt));
    assert!(attempt.next_command().is_none());
    assert_eq!(fs::read(&target).expect("read restored target"), HELLO);
}

#[test]
fn sync_confirmed_readback_rejects_swapped_inode_with_same_bytes() {
    let fixture = Fixture::new("readback-swap");
    let dir = fixture.dir("vault");
    let target = dir.join("note.md");
    let backup = dir.join("note-old.md");
    let mut port = bind_port(&dir, "note.md");
    let mut attempt = absent_attempt("attempt-swap", HELLO);
    let mut swapped = false;
    run_attempt(&mut port, &mut attempt, |command| {
        if matches!(command, CommitCommand::ReadBack) && !swapped {
            fs::rename(&target, &backup).expect("move published inode");
            fs::write(&target, HELLO).expect("new inode with candidate bytes");
            swapped = true;
        }
    });
    assert!(swapped, "read-back command was never reached");
    assert_eq!(
        reconcile_ticket(&attempt).cause(),
        ReconcileCause::ReadBackFailed
    );
    assert_eq!(attempt.reconcile_once(&mut port), Decided(CandidatePresent));
    assert!(still_reconciling(&attempt));
    assert_eq!(fs::read(&target).expect("read swapped target"), HELLO);
}

#[test]
fn execute_cancels_after_stage_without_creating_target() {
    let fixture = Fixture::new("exec-cancel");
    let dir = fixture.dir("vault");
    let mut port = bind_port(&dir, "note.md");
    let mut polls = 0;
    let mut attempt = CommitAttempt::execute(
        request("attempt-exec-cancel", Baseline::Absent, None, HELLO),
        &mut port,
        || {
            polls += 1;
            polls > 1
        },
    );
    assert_eq!(polls, 2);
    assert_not_published(&attempt, RefusalReason::Cancelled);
    assert!(!dir.join("note.md").exists());
    assert!(entry_names(&dir).is_empty());
    assert!(attempt.next_command().is_none());
}
