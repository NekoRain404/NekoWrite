use super::*;
use nekooffice_app::startup_migration::root_session::{
    RootAuthorizationResult, RootSession, RootSessionError,
};

#[test]
fn consumer_lease_blocks_reauthorization_until_guard_drop_and_requires_current_root()
-> Result<(), String> {
    let base = fresh_base("consumer-lease");
    let mut session = RootSession::new();
    assert!(session.settings_consumer().is_none());
    assert!(session.can_begin_authorization());
    let auth = session.begin_authorization().expect("begin");
    assert!(session.settings_consumer().is_none());
    assert!(!session.can_begin_authorization());
    let root = create_verified_root(&base, auth.generation().get());
    assert_eq!(
        session.complete_authorized(auth, root),
        RootAuthorizationResult::Installed
    );
    assert!(session.settings_consumer().is_some());
    let guard = session.settings_consumer().expect("guard");
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::SettingsConsumerActive)
    );
    session.invalidate();
    assert!(session.current().is_none());
    assert_eq!(
        session.begin_authorization().err(),
        Some(RootSessionError::SettingsConsumerActive)
    );
    assert!(!session.can_begin_authorization());
    drop(guard);
    assert!(session.can_begin_authorization());
    let next = session.begin_authorization().expect("after guard drop");
    assert_eq!(next.generation().get(), 2);
    assert!(session.settings_consumer().is_none());
    assert!(session.complete_failed(next));
    Ok(())
}
