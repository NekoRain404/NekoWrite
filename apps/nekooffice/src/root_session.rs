//! App-owned single holder of an authorized root capability for this session.
//!
//! `VerifiedRoot` stays private inside the session; `current()` only exposes
//! a borrowed handle whose consumers must call the platform `check_current`
//! contract before every use. No path, fd or reconstructible authority is
//! exposed to UI code.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_platform::{
    RootCurrentState, VerificationGeneration, VerifiedRoot, VerifiedRootPort,
};

#[path = "root_session/consumer.rs"]
mod consumer;
pub use consumer::SettingsConsumerGuard;
#[cfg(debug_assertions)]
pub use consumer::{install_test_settings_port, remove_test_settings_port};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootSessionError {
    CurrentPresent,
    AuthorizationPending,
    RecheckInFlight,
    GenerationExhausted,
    SettingsConsumerActive,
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
    settings_consumers: Arc<AtomicUsize>,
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
            settings_consumers: Arc::new(AtomicUsize::new(0)),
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

    pub fn can_begin_authorization(&self) -> bool {
        self.settings_consumers.load(Ordering::SeqCst) == 0
            && self.current.is_none()
            && self.pending.is_none()
            && self.recheck.is_none()
    }

    /// Sole way for app consumers to obtain a settings file port. It binds the
    /// platform port to a session lease; re-authorization stays blocked until
    /// every guard (and its in-flight worker) has dropped.
    pub fn settings_consumer(&self) -> Option<SettingsConsumerGuard> {
        if self.invalid || self.pending.is_some() || self.recheck.is_some() {
            return None;
        }
        let root = self.current.as_ref()?;
        consumer::settings_consumer(root, &self.settings_consumers)
    }

    pub fn begin_authorization(&mut self) -> Result<RootAuthorization, RootSessionError> {
        if self.settings_consumers.load(Ordering::SeqCst) > 0 {
            return Err(RootSessionError::SettingsConsumerActive);
        }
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
#[path = "root_session/tests.rs"]
mod tests;
