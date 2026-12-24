//! Frozen presentation copy and finite outcome kinds for VerifiedRoot
//! authorization. Mapping is mode-aware: Create and Verify never share a
//! misleading "nothing changed" claim.

use nekooffice_migration::RootUseMode;
use nekooffice_platform::{VerifiedRootOutcome, VerifiedRootRefusal};

use crate::startup_migration::root_session::RootAuthorizationResult;

use super::location_rows::PanelRow;

pub(super) const READY_STATUS: &str =
    "Data folder authorized for this session. Settings, documents and services are not connected.";
pub(super) const INVALID_STATUS: &str = "The data folder authorization is no longer current; settings, documents and services are not connected.";
pub(super) const CONFIRM_CREATE_TITLE: &str = "Create and use data folder";
pub(super) const CONFIRM_VERIFY_TITLE: &str = "Verify and use data folder";
pub(super) const CONFIRM_CREATE_IMPACT: &str = "This creates only the empty data folder and its root record, then authorizes the folder for this session. No files are migrated or opened, and no settings, documents or services are connected.";
pub(super) const CONFIRM_VERIFY_IMPACT: &str = "This verifies the existing data folder record and authorizes it for this session. Nothing is created, overwritten or deleted, and no settings, documents or services are connected.";
pub(super) const CONFIRM_CREATE_ACTION: &str = "Create and use";
pub(super) const CONFIRM_VERIFY_ACTION: &str = "Verify and use";
pub(super) const CONFIRM_CANCEL: &str = "Cancel";
pub(super) const RUNNING_TITLE: &str = "Authorizing data folder";
pub(super) const RUNNING_MESSAGE: &str = "Authorizing the checked data folder for this session…";
pub(super) const RUNNING_CANCEL_REQUESTED: &str =
    "Cancellation requested; waiting for the authorization operation to stop…";
pub(super) const RUNNING_CANCEL: &str = "Cancel";
pub(super) const RUNNING_CLOSE: &str = "Close";
pub(super) const RETRY_LABEL: &str = "Retry";
pub(super) const CLOSE_LABEL: &str = "Close";
pub(super) const RECHECK_LABEL: &str = "Check data folder again";
pub(super) const REFUSED_CREATE: &str =
    "The data folder was not authorized; nothing was created or changed.";
pub(super) const REFUSED_VERIFY: &str = "The existing data folder was not authorized; nothing was created, overwritten or deleted, and no settings or services are connected.";
pub(super) const CANCELLED: &str =
    "Data folder authorization was cancelled; no folder or record was changed.";
pub(super) const MAY_HAVE_CHANGED: &str = "The folder or root record may have been created but could not be confirmed; it was not authorized, nothing was removed, and no settings or services are connected.";
pub(super) const INDETERMINATE: &str = "The existing data folder could not be verified; it was not authorized or changed, and no settings or services are connected.";
pub(super) const STALE: &str = "The checked data locations are no longer current; no data folder was authorized or changed. Run the check again.";
pub(super) const BUSY: &str =
    "Another data-folder operation is still finishing; no data folder was authorized or changed.";
pub(super) const EXHAUSTED: &str = "Could not start data-folder authorization because the in-memory ticket or generation is exhausted; no folder or record was changed.";
pub(super) const WORKER_PANIC_CREATE: &str = "The folder or root record may have been created but could not be confirmed; it was not authorized, nothing was removed, and no settings or services are connected.";
pub(super) const WORKER_PANIC_VERIFY: &str = "The existing data folder could not be verified; it was not authorized or changed, and no settings or services are connected.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VerifiedRootResultKind {
    Authorized,
    Refused,
    MayHaveChanged,
    Indeterminate,
    Cancelled,
    Stale,
    Busy,
    Rejected,
}

impl VerifiedRootResultKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Authorized => "authorized",
            Self::Refused => "refused",
            Self::MayHaveChanged => "may-have-changed",
            Self::Indeterminate => "indeterminate",
            Self::Cancelled => "cancelled",
            Self::Stale => "stale",
            Self::Busy => "busy",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VerifiedRootOutcomeView {
    pub(super) kind: VerifiedRootResultKind,
    pub(super) message: String,
    pub(super) can_retry: bool,
}

impl VerifiedRootOutcomeView {
    fn new(kind: VerifiedRootResultKind, message: &str, can_retry: bool) -> Self {
        Self {
            kind,
            message: message.to_owned(),
            can_retry,
        }
    }

    pub(super) fn authorized() -> Self {
        Self::new(VerifiedRootResultKind::Authorized, READY_STATUS, false)
    }

    pub(super) fn refused(mode: RootUseMode) -> Self {
        let message = match mode {
            RootUseMode::CreateFresh => REFUSED_CREATE,
            RootUseMode::VerifyExisting => REFUSED_VERIFY,
        };
        Self::new(VerifiedRootResultKind::Refused, message, true)
    }

    pub(super) fn cancelled() -> Self {
        Self::new(VerifiedRootResultKind::Cancelled, CANCELLED, true)
    }

    pub(super) fn may_have_changed() -> Self {
        Self::new(
            VerifiedRootResultKind::MayHaveChanged,
            MAY_HAVE_CHANGED,
            true,
        )
    }

    pub(super) fn indeterminate() -> Self {
        Self::new(VerifiedRootResultKind::Indeterminate, INDETERMINATE, true)
    }

    pub(super) fn stale() -> Self {
        Self::new(VerifiedRootResultKind::Stale, STALE, true)
    }

    pub(super) fn busy() -> Self {
        Self::new(VerifiedRootResultKind::Busy, BUSY, true)
    }

    pub(super) fn exhausted() -> Self {
        Self::new(VerifiedRootResultKind::Rejected, EXHAUSTED, true)
    }

    pub(super) fn worker_panic(mode: RootUseMode) -> Self {
        match mode {
            RootUseMode::CreateFresh => Self::new(
                VerifiedRootResultKind::MayHaveChanged,
                WORKER_PANIC_CREATE,
                true,
            ),
            RootUseMode::VerifyExisting => Self::new(
                VerifiedRootResultKind::Indeterminate,
                WORKER_PANIC_VERIFY,
                true,
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VerifiedRootConfirmView {
    pub(super) mode: RootUseMode,
    pub(super) rows: Vec<PanelRow>,
    pub(super) target: String,
}

impl VerifiedRootConfirmView {
    pub(super) fn title(&self) -> &'static str {
        match self.mode {
            RootUseMode::CreateFresh => CONFIRM_CREATE_TITLE,
            RootUseMode::VerifyExisting => CONFIRM_VERIFY_TITLE,
        }
    }

    pub(super) fn impact(&self) -> &'static str {
        match self.mode {
            RootUseMode::CreateFresh => CONFIRM_CREATE_IMPACT,
            RootUseMode::VerifyExisting => CONFIRM_VERIFY_IMPACT,
        }
    }

    pub(super) fn action(&self) -> &'static str {
        match self.mode {
            RootUseMode::CreateFresh => CONFIRM_CREATE_ACTION,
            RootUseMode::VerifyExisting => CONFIRM_VERIFY_ACTION,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum VerifiedRootView {
    Idle,
    Confirm(VerifiedRootConfirmView),
    Running,
    Outcome(VerifiedRootOutcomeView),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum VerifiedRootPresentation {
    Never,
    Ready { target: String },
    Invalid,
}

/// Mode-aware mapping for the platform outcome. An unexpected verification
/// `MayHaveChanged` is mapped to the indeterminate read-only copy.
pub(super) fn map_platform_outcome(
    mode: RootUseMode,
    outcome: VerifiedRootOutcome,
    authorized: bool,
) -> VerifiedRootOutcomeView {
    match mode {
        RootUseMode::CreateFresh => match outcome {
            VerifiedRootOutcome::Authorized(_) if authorized => {
                VerifiedRootOutcomeView::authorized()
            }
            VerifiedRootOutcome::Authorized(_) => VerifiedRootOutcomeView::may_have_changed(),
            VerifiedRootOutcome::Refused(VerifiedRootRefusal::Cancelled) => {
                VerifiedRootOutcomeView::cancelled()
            }
            VerifiedRootOutcome::Refused(_) => VerifiedRootOutcomeView::refused(mode),
            VerifiedRootOutcome::MayHaveChanged | VerifiedRootOutcome::Indeterminate => {
                VerifiedRootOutcomeView::may_have_changed()
            }
        },
        RootUseMode::VerifyExisting => match outcome {
            VerifiedRootOutcome::Authorized(_) if authorized => {
                VerifiedRootOutcomeView::authorized()
            }
            VerifiedRootOutcome::Authorized(_) => VerifiedRootOutcomeView::indeterminate(),
            VerifiedRootOutcome::Refused(VerifiedRootRefusal::Cancelled) => {
                VerifiedRootOutcomeView::cancelled()
            }
            VerifiedRootOutcome::Refused(_) => VerifiedRootOutcomeView::refused(mode),
            VerifiedRootOutcome::MayHaveChanged | VerifiedRootOutcome::Indeterminate => {
                VerifiedRootOutcomeView::indeterminate()
            }
        },
    }
}

/// Map `complete_authorized`'s result to the session side effect and outcome.
/// Any non-Installed branch invalidates the session and shows no Ready state.
pub(super) fn install_outcome(
    mode: RootUseMode,
    result: RootAuthorizationResult,
) -> (bool, VerifiedRootOutcomeView) {
    match result {
        RootAuthorizationResult::Installed => (false, VerifiedRootOutcomeView::authorized()),
        RootAuthorizationResult::DiscardedCurrentPresent | RootAuthorizationResult::Stale => {
            let outcome = match mode {
                RootUseMode::CreateFresh => VerifiedRootOutcomeView::may_have_changed(),
                RootUseMode::VerifyExisting => VerifiedRootOutcomeView::indeterminate(),
            };
            (true, outcome)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_installed_authorization_never_maps_to_authorized_or_ready() {
        for mode in [RootUseMode::CreateFresh, RootUseMode::VerifyExisting] {
            let (invalidate, outcome) =
                install_outcome(mode, RootAuthorizationResult::DiscardedCurrentPresent);
            assert!(invalidate);
            assert_ne!(outcome.kind, VerifiedRootResultKind::Authorized);
            assert_eq!(
                outcome.kind.label(),
                match mode {
                    RootUseMode::CreateFresh => "may-have-changed",
                    RootUseMode::VerifyExisting => "indeterminate",
                }
            );
            let (invalidate, outcome) = install_outcome(mode, RootAuthorizationResult::Stale);
            assert!(invalidate);
            assert_ne!(outcome.kind, VerifiedRootResultKind::Authorized);
            let (invalidate, outcome) = install_outcome(mode, RootAuthorizationResult::Installed);
            assert!(!invalidate);
            assert_eq!(outcome.kind, VerifiedRootResultKind::Authorized);
            assert_eq!(outcome.message, READY_STATUS);
        }
    }
}
