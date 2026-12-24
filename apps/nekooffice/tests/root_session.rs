//! Public RootSession lifecycle tests with real Linux VerifiedRoot handles.

#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_app::startup_migration::root_session::{
    RootAuthorizationResult, RootSession, RootSessionError,
};
use nekooffice_migration::fresh_root::{CancelFlag, FreshRootRequest, RootRecord};
use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, VerificationGeneration, VerifiedRoot,
    VerifiedRootOutcome, VerifiedRootPort,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn base(tag: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-root-session");
    std::fs::create_dir_all(&root).expect("root");
    let root = std::fs::canonicalize(root).expect("canonical root");
    let dir = root.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("base");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("base mode");
    dir
}

fn request(base: &Path) -> FreshRootRequest {
    let target = base.join("nekooffice");
    let record = RootRecord::fresh_empty(target.as_os_str().as_bytes())
        .expect("record")
        .encode();
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request")
}

fn create_root(base: &Path, generation: VerificationGeneration) -> VerifiedRoot {
    match LinuxVerifiedRootPort::new().create_fresh(&request(base), generation, &CancelFlag::new())
    {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected create outcome: {other:?}"),
    }
}

#[test]
fn begin_requires_no_current_or_pending_and_installs_checked_root() {
    let mut session = RootSession::new();
    assert!(session.current().is_none());
    assert!(!session.is_invalid());
    let auth = session.begin_authorization().expect("first begin");
    assert_eq!(auth.generation().get(), 1);
    assert!(session.current().is_none());
    assert!(session.has_pending());
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::AuthorizationPending)
    );
    assert!(session.complete_failed(auth));
    assert!(!session.has_pending());
    let auth = session.begin_authorization().expect("second begin");
    assert_eq!(auth.generation().get(), 2);
    let base_dir = base("install");
    let root = create_root(&base_dir, auth.generation());
    assert_eq!(
        session.complete_authorized(auth, root),
        RootAuthorizationResult::Installed
    );
    assert!(session.current().is_some());
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::CurrentPresent)
    );
    session.invalidate();
    assert!(session.current().is_none());
    assert!(session.is_invalid());
    let next = session.begin_authorization().expect("after invalidate");
    assert_eq!(next.generation().get(), 3);
    assert!(session.complete_failed(next));
}

#[test]
fn mismatched_tokens_and_generations_are_dropped_without_touching_state() {
    let mut first = RootSession::new();
    let first_auth = first.begin_authorization().expect("first");
    assert!(first.complete_failed(first_auth));
    let second_auth = first.begin_authorization().expect("second");
    assert!(!first.complete_failed(first_auth));
    assert!(first.has_pending());
    assert!(first.complete_failed(second_auth));

    let mut pending = RootSession::new();
    let old = pending.begin_authorization().expect("old");
    assert!(pending.complete_failed(old));
    let fresh = pending.begin_authorization().expect("fresh");
    let old_root = create_root(&base("old-token"), old.generation());
    assert_eq!(
        pending.complete_authorized(old, old_root),
        RootAuthorizationResult::Stale
    );
    assert!(pending.has_pending());
    assert!(pending.current().is_none());
    assert!(pending.complete_failed(fresh));

    let mut owner = RootSession::new();
    let owner_auth = owner.begin_authorization().expect("owner");
    let owner_root = create_root(&base("owner"), owner_auth.generation());
    let owner_identity = owner_root.identity();
    assert_eq!(
        owner.complete_authorized(owner_auth, owner_root),
        RootAuthorizationResult::Installed
    );
    let mut other = RootSession::new();
    let other_auth = other.begin_authorization().expect("other");
    let other_root = create_root(&base("other"), other_auth.generation());
    assert_eq!(
        owner.complete_authorized(other_auth, other_root),
        RootAuthorizationResult::Stale
    );
    assert_eq!(
        owner.current().expect("old current kept").identity(),
        owner_identity
    );

    let mut mismatch = RootSession::new();
    let auth = mismatch.begin_authorization().expect("mismatch");
    let wrong_generation = VerificationGeneration::new(auth.generation().get() + 1).expect("gen");
    let root = create_root(&base("mismatch"), wrong_generation);
    assert_eq!(
        mismatch.complete_authorized(auth, root),
        RootAuthorizationResult::Stale
    );
    assert!(mismatch.current().is_none());
    assert!(!mismatch.has_pending());
}

#[test]
fn recheck_keeps_current_and_stale_drops_handle_and_reauthorization_uses_new_generation() {
    let base_dir = base("recheck");
    let mut session = RootSession::new();
    let auth = session.begin_authorization().expect("begin");
    let root = create_root(&base_dir, auth.generation());
    let identity = root.identity();
    assert_eq!(
        session.complete_authorized(auth, root),
        RootAuthorizationResult::Installed
    );
    let port = LinuxVerifiedRootPort::new();
    assert_eq!(session.recheck_current(&port), RootCurrentState::Current);
    assert_eq!(session.current().expect("current").identity(), identity);

    let moved = base_dir.join("moved");
    std::fs::rename(base_dir.join("nekooffice"), &moved).expect("move root");
    assert_eq!(session.recheck_current(&port), RootCurrentState::Stale);
    assert!(session.current().is_none());
    assert!(session.is_invalid());
    assert!(!session.complete_failed(auth));

    std::fs::rename(&moved, base_dir.join("nekooffice")).expect("restore root path");
    let auth2 = session.begin_authorization().expect("reauthorize");
    assert_eq!(auth2.generation().get(), 2);
    let root2 = create_root(&base("reauthorize"), auth2.generation());
    assert_eq!(
        session.complete_authorized(auth2, root2),
        RootAuthorizationResult::Installed
    );
    assert!(!session.is_invalid());
    assert_eq!(
        session.current().expect("new").generation(),
        auth2.generation()
    );
}

#[test]
fn deleted_record_or_guard_or_unreadable_base_makes_current_stale() {
    let base_dir = base("record");
    let mut session = RootSession::new();
    let auth = session.begin_authorization().expect("begin");
    let root = create_root(&base_dir, auth.generation());
    session.complete_authorized(auth, root);
    std::fs::remove_file(base_dir.join("nekooffice/.nekooffice-root")).expect("remove record");
    assert_eq!(
        session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );
    assert!(session.current().is_none());
    assert!(session.is_invalid());

    let guarded = base("guard");
    let mut guarded_session = RootSession::new();
    let auth = guarded_session.begin_authorization().expect("begin");
    let root = create_root(&guarded, auth.generation());
    guarded_session.complete_authorized(auth, root);
    std::fs::write(guarded.join("nekooffice.migration"), b"x").expect("guard");
    assert_eq!(
        guarded_session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );

    let missing = base("missing");
    let mut missing_session = RootSession::new();
    let auth = missing_session.begin_authorization().expect("begin");
    let root = create_root(&missing, auth.generation());
    missing_session.complete_authorized(auth, root);
    std::fs::remove_dir_all(&missing).expect("remove base");
    assert_eq!(
        missing_session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );
}

#[test]
fn generation_exhaustion_and_restart_leave_no_root_or_pending() {
    let mut exhausted = RootSession::with_generation_seed(u64::MAX);
    assert_eq!(
        exhausted.begin_authorization().err(),
        Some(RootSessionError::GenerationExhausted)
    );
    assert!(!exhausted.has_pending());
    assert!(exhausted.current().is_none());
    let mut fresh = RootSession::new();
    assert!(fresh.current().is_none());
    assert!(!fresh.is_invalid());
    let auth = fresh.begin_authorization().expect("fresh");
    assert_eq!(auth.generation().get(), 1);
}

#[test]
fn history_guard_defers_invalidate_and_blocks_recheck_and_reauthorization() {
    let base_dir = base("history");
    let mut session = RootSession::new();
    let auth = session.begin_authorization().expect("begin");
    let root = create_root(&base_dir, auth.generation());
    assert_eq!(
        session.complete_authorized(auth, root),
        RootAuthorizationResult::Installed
    );
    let guard = session.history_consumer().expect("history guard");
    assert!(session.history_consumers_active());
    session.invalidate();
    assert!(session.current().is_some());
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::HistoryConsumerActive)
    );
    assert_eq!(
        session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );
    assert!(session.current().is_some());
    drop(guard);
    assert!(session.current().is_none());
    assert!(session.is_invalid());
    assert!(session.settings_consumer().is_none());
    assert!(session.history_consumer().is_none());
    assert_eq!(
        session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );
    let next = session.begin_authorization().expect("after guard drop");
    assert_eq!(next.generation().get(), 2);
}

#[test]
fn trash_guard_defers_invalidation_blocks_recheck_and_reauthorization_until_drop() {
    let base_dir = base("trash");
    let mut session = RootSession::new();
    let auth = session.begin_authorization().expect("begin");
    let root = create_root(&base_dir, auth.generation());
    let identity = root.identity();
    assert_eq!(
        session.complete_authorized(auth, root),
        RootAuthorizationResult::Installed
    );
    let guard = session.trash_consumer().expect("trash guard");
    assert!(session.trash_consumers_active());
    assert!(
        guard.port().contains_target(
            &nekooffice_platform::SelectedFileTarget::new(
                base_dir.join("nekooffice/file.md").into_os_string()
            )
            .expect("target")
        )
    );
    session.invalidate();
    assert!(session.current().is_some());
    assert!(!session.is_invalid());
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::TrashConsumerActive)
    );
    assert_eq!(
        session.recheck_current(&LinuxVerifiedRootPort::new()),
        RootCurrentState::Stale
    );
    // A blocked recheck must not have dropped or invalidated the held root.
    assert!(session.current().is_some());
    assert!(!session.is_invalid());
    assert_eq!(session.current().expect("current").identity(), identity);
    drop(guard);
    assert!(session.current().is_none());
    assert!(session.is_invalid());
    assert!(session.trash_consumer().is_none());
    let next = session.begin_authorization().expect("after guard drop");
    assert_eq!(next.generation().get(), 2);
    let new_root = create_root(&base("trash-new"), next.generation());
    assert_eq!(
        session.complete_authorized(next, new_root),
        RootAuthorizationResult::Installed
    );
    assert_eq!(
        session.current().expect("new").generation().get(),
        next.generation().get()
    );
}
