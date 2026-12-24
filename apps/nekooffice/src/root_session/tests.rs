use super::*;
use nekooffice_migration::fresh_root::{CancelFlag, FreshRootRequest, RootRecord};
use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, VerifiedRootOutcome, VerifiedRootPort,
};
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn base(tag: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko-root-session-unit");
    std::fs::create_dir_all(&root).expect("unit root");
    let root = std::fs::canonicalize(root).expect("canonical unit root");
    let dir = root.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("unit base");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("unit base mode");
    dir
}

fn create_root(base: &std::path::Path, generation: VerificationGeneration) -> VerifiedRoot {
    let target = base.join("nekooffice");
    let record = RootRecord::fresh_empty(target.as_os_str().as_bytes())
        .expect("record")
        .encode();
    let request = FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request");
    match LinuxVerifiedRootPort::new().create_fresh(&request, generation, &CancelFlag::new()) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected create outcome: {other:?}"),
    }
}

#[test]
fn complete_authorized_with_unexpected_current_discards_new_root() {
    let gen1 = VerificationGeneration::new(1).expect("gen1");
    let gen2 = VerificationGeneration::new(2).expect("gen2");
    let mut session = RootSession::new();
    let root1 = create_root(&base("old"), gen1);
    let identity1 = root1.identity();
    session.current = Some(root1);
    session.pending = Some(gen2);
    let root2 = create_root(&base("new"), gen2);
    let result = session.complete_authorized(RootAuthorization { generation: gen2 }, root2);
    assert_eq!(result, RootAuthorizationResult::DiscardedCurrentPresent);
    let current = session.current().expect("old current retained");
    assert_eq!(current.identity(), identity1);
    assert_eq!(current.generation(), gen1);
    assert!(!session.has_pending());
    assert!(!session.is_invalid());
}

#[test]
fn abnormal_recheck_and_fail_paths_clear_handle_and_mark_invalid() {
    let gen1 = VerificationGeneration::new(1).expect("gen1");
    let gen2 = VerificationGeneration::new(2).expect("gen2");

    let mut mismatch = RootSession::new();
    let auth = mismatch.begin_authorization().expect("begin");
    let root = create_root(&base("recheck-token"), gen1);
    mismatch.complete_authorized(auth, root);
    let recheck = mismatch.begin_recheck().expect("recheck");
    let state = mismatch.complete_recheck(
        RootAuthorization { generation: gen2 },
        recheck.root,
        RootCurrentState::Current,
    );
    assert_eq!(state, RootCurrentState::Stale);
    assert!(!mismatch.is_rechecking());
    assert!(mismatch.current().is_none());
    assert!(mismatch.is_invalid());

    let mut failed = RootSession::new();
    let auth = failed.begin_authorization().expect("begin");
    let root = create_root(&base("recheck-fail"), gen1);
    failed.complete_authorized(auth, root);
    let _recheck = failed.begin_recheck().expect("recheck");
    assert_eq!(failed.fail_recheck(), RootCurrentState::Stale);
    assert!(!failed.is_rechecking());
    assert!(failed.current().is_none());
    assert!(failed.is_invalid());

    let mut unexpected = RootSession::new();
    let auth = unexpected.begin_authorization().expect("begin");
    let root = create_root(&base("recheck-current-a"), gen1);
    unexpected.complete_authorized(auth, root);
    let recheck = unexpected.begin_recheck().expect("recheck");
    unexpected.current = Some(create_root(&base("recheck-current-b"), gen1));
    let state = unexpected.complete_recheck(recheck.token, recheck.root, RootCurrentState::Current);
    assert_eq!(state, RootCurrentState::Stale);
    assert!(!unexpected.is_rechecking());
    assert!(unexpected.current().is_none());
    assert!(unexpected.is_invalid());
}

#[test]
fn cancellation_and_old_tokens_never_remove_new_pending_or_current() {
    let mut session = RootSession::new();
    let old = session.begin_authorization().expect("old");
    let old_failed = session.complete_failed(old);
    assert!(old_failed);
    let current_token = session.begin_authorization().expect("current");
    assert!(!session.complete_failed(old));
    assert!(session.has_pending());
    let generation = current_token.generation();
    let root = create_root(&base("keep"), generation);
    assert_eq!(
        session.complete_authorized(current_token, root),
        RootAuthorizationResult::Installed
    );
    let mut other = RootSession::new();
    let other_token = other.begin_authorization().expect("other");
    let other_root = create_root(&base("other"), other_token.generation());
    assert_eq!(
        session.complete_authorized(other_token, other_root),
        RootAuthorizationResult::Stale
    );
    assert!(session.current().is_some());
    assert!(!session.has_pending());
}

#[test]
fn trash_guard_blocks_authorization_and_delays_invalidation_until_drop() {
    let gen1 = VerificationGeneration::new(1).expect("gen1");
    let mut session = RootSession::new();
    let root = create_root(&base("trash-guard"), gen1);
    session.current = Some(root);
    let guard = session.trash_consumer().expect("trash guard");
    assert!(session.trash_consumers_active());
    assert_eq!(
        session.begin_authorization(),
        Err(RootSessionError::TrashConsumerActive)
    );
    session.invalidate();
    assert!(!session.is_invalid());
    assert!(session.current().is_some());
    drop(guard);
    assert!(session.is_invalid());
    assert!(session.current().is_none());
}

#[test]
fn old_trash_port_epoch_is_rejected_after_new_generation() {
    use nekooffice_platform::trash::{TrashListOutcome, TrashRootEpoch};
    let gen1 = VerificationGeneration::new(1).expect("gen1");
    let gen2 = VerificationGeneration::new(2).expect("gen2");
    let old = create_root(&base("trash-old"), gen1);
    let port = old.trash_port();
    assert!(matches!(
        port.list(TrashRootEpoch::new(gen2.get()).unwrap()),
        TrashListOutcome::Refused(_)
    ));
    let _new = create_root(&base("trash-new"), gen2);
    assert!(matches!(
        port.list(TrashRootEpoch::new(gen2.get()).unwrap()),
        TrashListOutcome::Refused(_)
    ));
}

#[test]
fn multiple_trash_guards_block_recheck_and_apply_invalidation_only_after_last_drop() {
    let gen1 = VerificationGeneration::new(1).expect("gen1");
    let mut session = RootSession::new();
    let root = create_root(&base("trash-multi"), gen1);
    session.current = Some(root);
    let first = session.trash_consumer().expect("first");
    let second = session.trash_consumer().expect("second");
    assert!(session.trash_consumers_active());
    assert_eq!(
        session.begin_recheck().err(),
        Some(RootSessionError::TrashConsumerActive)
    );
    session.invalidate();
    assert!(!session.is_invalid());
    assert!(session.current().is_some());
    drop(first);
    assert!(session.trash_consumers_active());
    assert!(session.current().is_some());
    assert_eq!(
        session.begin_authorization(),
        Err(RootSessionError::TrashConsumerActive)
    );
    drop(second);
    assert!(!session.trash_consumers_active());
    assert!(session.is_invalid());
    assert!(session.current().is_none());
    assert!(session.begin_authorization().is_ok());
}
