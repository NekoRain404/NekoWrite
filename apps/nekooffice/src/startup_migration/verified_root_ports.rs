//! Injected VerifiedRoot port defaults and shared pointer identity.

use std::sync::{Arc, OnceLock};

use nekooffice_migration::fresh_root::FreshRootRequest;
use nekooffice_platform::{
    CancelFlag, RootCurrentState, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome,
    VerifiedRootPort, VerifiedRootRefusal,
};

pub(crate) type SharedVerifiedRootPort = Arc<dyn VerifiedRootPort>;

struct UnavailableVerifiedRootPort;

impl VerifiedRootPort for UnavailableVerifiedRootPort {
    fn create_fresh(
        &self,
        _request: &FreshRootRequest,
        _generation: VerificationGeneration,
        _cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        VerifiedRootOutcome::Refused(VerifiedRootRefusal::Unavailable)
    }

    fn verify_existing(
        &self,
        _request: &FreshRootRequest,
        _generation: VerificationGeneration,
        _cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        VerifiedRootOutcome::Refused(VerifiedRootRefusal::Unavailable)
    }

    fn check_current(&self, _root: &VerifiedRoot) -> RootCurrentState {
        RootCurrentState::Stale
    }
}

pub(crate) fn unavailable_verified_root_port() -> SharedVerifiedRootPort {
    static DEFAULT: OnceLock<SharedVerifiedRootPort> = OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableVerifiedRootPort)))
}
