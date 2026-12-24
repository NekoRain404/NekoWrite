//! App-owned single holder of an authorized root capability for this session.
//!
//! `VerifiedRoot` stays private inside the session; `current()` only exposes
//! a borrowed handle whose consumers must call the platform `check_current`
//! contract before every use. No path, fd or reconstructible authority is
//! exposed to UI code.

use nekooffice_platform::{
    RootCurrentState, VerificationGeneration, VerifiedRoot, VerifiedRootPort,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootSessionError {
    CurrentPresent,
    AuthorizationPending,
    RecheckInFlight,
    GenerationExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootAuthorization {
    generation: VerificationGeneration,
}

impl RootAuthorization {
    pub fn generation(self) -> VerificationGeneration {
        self.generation
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootAuthorizationResult {
    Installed,
    DiscardedCurrentPresent,
    Stale,
}

pub struct RootRecheck {
    pub(crate) token: RootAuthorization,
    pub(crate) root: VerifiedRoot,
}

pub struct RootSession {
    current: Option<VerifiedRoot>,
    pending: Option<VerificationGeneration>,
    recheck: Option<VerificationGeneration>,
    next_generation: u64,
    invalid: bool,
}

impl Default for RootSession {
    fn default() -> Self {
        Self::new()
    }
}

impl RootSession {
    pub fn new() -> Self {
        Self::with_generation_seed(0)
    }

    /// Test/lifecycle seam: `last_used` is the last allocated generation.
    pub fn with_generation_seed(last_used: u64) -> Self {
        Self {
            current: None,
            pending: None,
            recheck: None,
            next_generation: last_used,
            invalid: false,
        }
    }

    pub fn current(&self) -> Option<&VerifiedRoot> {
        self.current.as_ref()
    }

    pub fn is_invalid(&self) -> bool {
        self.invalid
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_rechecking(&self) -> bool {
        self.recheck.is_some()
    }

    pub fn pending_generation(&self) -> Option<VerificationGeneration> {
        self.pending
    }

    fn next_generation_value(&mut self) -> Result<VerificationGeneration, RootSessionError> {
        let raw = self
            .next_generation
            .checked_add(1)
            .ok_or(RootSessionError::GenerationExhausted)?;
        let generation =
            VerificationGeneration::new(raw).ok_or(RootSessionError::GenerationExhausted)?;
        self.next_generation = raw;
        Ok(generation)
    }

    pub fn begin_authorization(&mut self) -> Result<RootAuthorization, RootSessionError> {
        if self.current.is_some() {
            return Err(RootSessionError::CurrentPresent);
        }
        if self.pending.is_some() {
            return Err(RootSessionError::AuthorizationPending);
        }
        if self.recheck.is_some() {
            return Err(RootSessionError::RecheckInFlight);
        }
        let generation = self.next_generation_value()?;
        self.pending = Some(generation);
        Ok(RootAuthorization { generation })
    }

    pub fn complete_authorized(
        &mut self,
        token: RootAuthorization,
        root: VerifiedRoot,
    ) -> RootAuthorizationResult {
        let matches_pending = self.pending == Some(token.generation);
        if !matches_pending {
            drop(root);
            return RootAuthorizationResult::Stale;
        }
        self.pending = None;
        if root.generation() != token.generation {
            drop(root);
            return RootAuthorizationResult::Stale;
        }
        if self.current.is_some() {
            drop(root);
            return RootAuthorizationResult::DiscardedCurrentPresent;
        }
        self.current = Some(root);
        self.invalid = false;
        RootAuthorizationResult::Installed
    }

    pub fn complete_failed(&mut self, token: RootAuthorization) -> bool {
        if self.pending == Some(token.generation) {
            self.pending = None;
            true
        } else {
            false
        }
    }

    pub fn invalidate(&mut self) {
        self.current = None;
        self.pending = None;
        self.recheck = None;
        self.invalid = true;
    }

    /// Clear only the in-flight authorization token; an authorized current
    /// root and a read-only currentness recheck stay untouched.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }

    /// A fresh read-only check has established new facts; an earlier stale
    /// authorization may be re-attempted only from that new snapshot.
    pub(crate) fn clear_invalid_after_fresh_check(&mut self) {
        if self.current.is_none() && self.pending.is_none() && self.recheck.is_none() {
            self.invalid = false;
        }
    }

    pub(crate) fn begin_recheck(&mut self) -> Result<RootRecheck, RootSessionError> {
        if self.pending.is_some() {
            return Err(RootSessionError::AuthorizationPending);
        }
        if self.recheck.is_some() {
            return Err(RootSessionError::RecheckInFlight);
        }
        let Some(root) = self.current.take() else {
            return Err(RootSessionError::CurrentPresent);
        };
        let token = RootAuthorization {
            generation: root.generation(),
        };
        self.recheck = Some(token.generation);
        Ok(RootRecheck { token, root })
    }

    /// Complete a recheck fail-closed: every abnormal outcome clears the
    /// recheck token, discards the root, drops any current handle and marks
    /// the session invalid.
    pub(crate) fn complete_recheck(
        &mut self,
        token: RootAuthorization,
        root: VerifiedRoot,
        state: RootCurrentState,
    ) -> RootCurrentState {
        let matches =
            self.recheck == Some(token.generation) && root.generation() == token.generation;
        self.recheck = None;
        if !matches {
            drop(root);
            self.current = None;
            self.invalid = true;
            return RootCurrentState::Stale;
        }
        match state {
            RootCurrentState::Current => {
                if self.current.is_some() {
                    drop(root);
                    self.current = None;
                    self.invalid = true;
                    return RootCurrentState::Stale;
                }
                self.current = Some(root);
                self.invalid = false;
                RootCurrentState::Current
            }
            RootCurrentState::Stale => {
                drop(root);
                self.current = None;
                self.invalid = true;
                RootCurrentState::Stale
            }
        }
    }

    pub(crate) fn fail_recheck(&mut self) -> RootCurrentState {
        self.recheck = None;
        self.current = None;
        self.invalid = true;
        RootCurrentState::Stale
    }

    /// Synchronous currentness check used by tests and single-use consumers;
    /// the UI runs the same platform call inside its blocking worker.
    pub fn recheck_current(&mut self, port: &dyn VerifiedRootPort) -> RootCurrentState {
        let Ok(auth) = self.begin_recheck() else {
            return RootCurrentState::Stale;
        };
        let state = port.check_current(&auth.root);
        self.complete_recheck(auth.token, auth.root, state)
    }
}

#[cfg(test)]
mod tests {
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
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .expect("unit base mode");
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
        let state =
            unexpected.complete_recheck(recheck.token, recheck.root, RootCurrentState::Current);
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
}
