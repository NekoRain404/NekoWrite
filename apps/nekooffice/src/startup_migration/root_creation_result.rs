//! Pure presentation mapping for fresh-root creation outcomes, driven only by
//! migration's validated outcome and finite refusal reasons.

use nekooffice_localization::MessageId;
use nekooffice_migration::fresh_root::{
    FreshRootBinding, FreshRootCreateOutcome, FreshRootObservationBinding, FreshRootObserveOutcome,
    FreshRootRefusal, FreshRootRequest, validate_created_outcome, validate_observed_outcome,
};

use super::root_creation::ConfirmView;

pub(super) const SUCCESS_TEXT: &str =
    "Empty folder structure observed; settings, documents and services are not connected.";
pub(super) const OBSERVED_TEXT: &str =
    "Empty folder record structure observed; no service permission granted.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutcomeKind {
    Success,
    Refused,
    AlreadyPresent,
    MayHaveChanged,
    Uncertain,
    Failed,
    Stale,
    Busy,
    Rejected,
}

impl OutcomeKind {
    #[cfg(test)]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Refused => "no-change",
            Self::AlreadyPresent => "already-present",
            Self::MayHaveChanged => "may-have-changed",
            Self::Uncertain => "uncertain",
            Self::Failed => "failed",
            Self::Stale => "stale",
            Self::Busy => "busy",
            Self::Rejected => "rejected",
        }
    }

    pub(super) fn message_id(self) -> MessageId {
        match self {
            Self::Success => MessageId::StartupKindSuccess,
            Self::Refused => MessageId::StartupKindNoChange,
            Self::AlreadyPresent => MessageId::StartupKindAlreadyPresent,
            Self::MayHaveChanged => MessageId::StartupKindMayHaveChanged,
            Self::Uncertain => MessageId::StartupKindUncertain,
            Self::Failed => MessageId::StartupKindFailed,
            Self::Stale => MessageId::StartupKindStale,
            Self::Busy => MessageId::StartupKindBusy,
            Self::Rejected => MessageId::StartupKindRejected,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CreationOutcomeView {
    pub(super) kind: OutcomeKind,
    pub(super) message: String,
    pub(super) can_retry: bool,
}

impl CreationOutcomeView {
    fn new(kind: OutcomeKind, message: &str, can_retry: bool) -> Self {
        Self {
            kind,
            message: message.to_owned(),
            can_retry,
        }
    }

    pub(super) fn success() -> Self {
        Self::new(OutcomeKind::Success, SUCCESS_TEXT, false)
    }

    pub(super) fn validation_failed() -> Self {
        Self::new(
            OutcomeKind::Uncertain,
            "Creation result could not be confirmed. The folder or its root record may exist or be incomplete; nothing was removed automatically and no settings, documents or services are connected.",
            true,
        )
    }

    pub(super) fn refused(reason: FreshRootRefusal) -> Self {
        let message = match reason {
            FreshRootRefusal::BaseMissing => {
                "The data base folder does not exist. Nothing was created; missing parent folders are not created."
            }
            FreshRootRefusal::BaseNotDirectory => {
                "The data base path is not a folder. Nothing was created."
            }
            FreshRootRefusal::BasePermissionDenied => {
                "Permission to open the data base folder was denied. Nothing was created."
            }
            FreshRootRefusal::BaseUnavailable => {
                "The data base folder is unavailable. Nothing was created."
            }
            FreshRootRefusal::UnsafeBase => {
                "The data base path was rejected as unsafe. Nothing was created."
            }
            FreshRootRefusal::Unsupported => {
                "Safe folder creation is not supported on this filesystem or platform. Nothing was created."
            }
            FreshRootRefusal::GuardPresent => {
                "A target entry is already present. Nothing was created or overwritten."
            }
            FreshRootRefusal::Cancelled => {
                "Creation was cancelled before the folder was created. Nothing was changed."
            }
        };
        Self::new(OutcomeKind::Refused, message, true)
    }

    pub(super) fn already_present() -> Self {
        Self::new(
            OutcomeKind::AlreadyPresent,
            "The target folder already exists. Existing data was kept and nothing was overwritten; run the check again before any further attempt.",
            true,
        )
    }

    pub(super) fn may_have_changed() -> Self {
        Self::new(
            OutcomeKind::MayHaveChanged,
            "Creation may have left partial entries or residue in the target folder. The target is in an uncertain state, nothing was removed automatically, and a new confirmation is required before trying again.",
            true,
        )
    }

    pub(super) fn indeterminate() -> Self {
        Self::new(
            OutcomeKind::Uncertain,
            "The result of creation is unknown. The target folder or root record may be present or incomplete, nothing was removed automatically, and a new confirmation is required before trying again.",
            true,
        )
    }

    pub(super) fn worker_failed(message: &str) -> Self {
        Self {
            kind: OutcomeKind::Failed,
            message: format!(
                "Creation worker failed unexpectedly ({message}). The target folder or root record may be present or incomplete; nothing was removed automatically and no settings, documents or services are connected."
            ),
            can_retry: true,
        }
    }

    pub(super) fn stale() -> Self {
        Self::new(
            OutcomeKind::Stale,
            "The checked result is no longer current. No folder or record was written; run the check again.",
            true,
        )
    }

    pub(super) fn busy() -> Self {
        Self::new(
            OutcomeKind::Busy,
            "A previous operation is still finishing. No folder or record was written; retry the check once it finishes.",
            true,
        )
    }

    pub(super) fn binding_failed() -> Self {
        Self::new(
            OutcomeKind::Rejected,
            "The checked result could not be bound. No folder or record was written; run the check again.",
            true,
        )
    }

    pub(super) fn rejected(message: &str) -> Self {
        Self::new(OutcomeKind::Rejected, message, true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CreationView {
    Idle,
    Confirm(ConfirmView),
    Running,
    Outcome(CreationOutcomeView),
}

pub(super) fn map_create_outcome(
    binding: &FreshRootBinding,
    request: &FreshRootRequest,
    outcome: FreshRootCreateOutcome,
) -> CreationOutcomeView {
    match &outcome {
        FreshRootCreateOutcome::CreatedConfirmed(_) => {
            // Only migration's pure validator may turn a raw observation into
            // a limited structural receipt; nothing here opens services.
            match validate_created_outcome(binding, request, &outcome) {
                Ok(_receipt) => CreationOutcomeView::success(),
                Err(_) => CreationOutcomeView::validation_failed(),
            }
        }
        FreshRootCreateOutcome::RefusedNoChange(reason) => CreationOutcomeView::refused(*reason),
        FreshRootCreateOutcome::AlreadyPresent => CreationOutcomeView::already_present(),
        FreshRootCreateOutcome::MayHaveChanged => CreationOutcomeView::may_have_changed(),
        FreshRootCreateOutcome::Indeterminate => CreationOutcomeView::indeterminate(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObservationKind {
    Observed,
    Uncertain,
    Failed,
    Busy,
    Stale,
    Rejected,
}

impl ObservationKind {
    #[cfg(test)]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Uncertain => "uncertain",
            Self::Failed => "failed",
            Self::Busy => "busy",
            Self::Stale => "stale",
            Self::Rejected => "rejected",
        }
    }

    pub(super) fn message_id(self) -> MessageId {
        match self {
            Self::Observed => MessageId::StartupKindObserved,
            Self::Uncertain => MessageId::StartupKindUncertain,
            Self::Failed => MessageId::StartupKindFailed,
            Self::Busy => MessageId::StartupKindBusy,
            Self::Stale => MessageId::StartupKindStale,
            Self::Rejected => MessageId::StartupKindRejected,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObservationOutcomeView {
    pub(super) kind: ObservationKind,
    pub(super) message: String,
}

impl ObservationOutcomeView {
    fn new(kind: ObservationKind, message: &str) -> Self {
        Self {
            kind,
            message: message.to_owned(),
        }
    }

    pub(super) fn observed() -> Self {
        Self::new(ObservationKind::Observed, OBSERVED_TEXT)
    }

    pub(super) fn validation_failed() -> Self {
        Self::new(
            ObservationKind::Uncertain,
            "The existing folder could not be observed as an empty root record structure. No service permission was granted.",
        )
    }

    pub(super) fn worker_failed(message: &str) -> Self {
        Self {
            kind: ObservationKind::Failed,
            message: format!(
                "Read-only observation worker failed unexpectedly ({message}). No service permission is granted."
            ),
        }
    }

    pub(super) fn busy() -> Self {
        Self::new(
            ObservationKind::Busy,
            "A previous operation is still finishing. No folder or record was read; retry the check once it finishes.",
        )
    }

    pub(super) fn stale() -> Self {
        Self::new(
            ObservationKind::Stale,
            "The checked result is no longer current. No folder or record was read; run the check again.",
        )
    }

    pub(super) fn rejected(message: &str) -> Self {
        Self::new(ObservationKind::Rejected, message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ObservationView {
    Idle,
    Running,
    Outcome(ObservationOutcomeView),
}

pub(super) fn map_observed_outcome(
    binding: &FreshRootObservationBinding,
    request: &FreshRootRequest,
    outcome: FreshRootObserveOutcome,
) -> ObservationOutcomeView {
    match &outcome {
        FreshRootObserveOutcome::Observed(_) => {
            // Observed snapshots are strictly read-only and can never become
            // a creation receipt.
            match validate_observed_outcome(binding, request, &outcome) {
                Ok(_snapshot) => ObservationOutcomeView::observed(),
                Err(_) => ObservationOutcomeView::validation_failed(),
            }
        }
        FreshRootObserveOutcome::Indeterminate => ObservationOutcomeView::validation_failed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MessageId::{
        StartupKindAlreadyPresent, StartupKindBusy, StartupKindFailed, StartupKindMayHaveChanged,
        StartupKindNoChange, StartupKindObserved, StartupKindRejected, StartupKindStale,
        StartupKindSuccess, StartupKindUncertain,
    };

    fn check_outcome(kind: OutcomeKind, label: &str, id: MessageId) {
        assert_eq!(kind.label(), label);
        assert_eq!(kind.message_id(), id);
        assert!(!id.critical());
    }

    fn check_observation(kind: ObservationKind, label: &str, id: MessageId) {
        assert_eq!(kind.label(), label);
        assert_eq!(kind.message_id(), id);
        assert!(!id.critical());
    }

    #[test]
    fn outcome_kinds_map_to_shared_startup_kind_ids_and_keep_raw_labels() {
        check_outcome(OutcomeKind::Success, "success", StartupKindSuccess);
        check_outcome(OutcomeKind::Refused, "no-change", StartupKindNoChange);
        check_outcome(
            OutcomeKind::AlreadyPresent,
            "already-present",
            StartupKindAlreadyPresent,
        );
        check_outcome(
            OutcomeKind::MayHaveChanged,
            "may-have-changed",
            StartupKindMayHaveChanged,
        );
        check_outcome(OutcomeKind::Uncertain, "uncertain", StartupKindUncertain);
        check_outcome(OutcomeKind::Failed, "failed", StartupKindFailed);
        check_outcome(OutcomeKind::Stale, "stale", StartupKindStale);
        check_outcome(OutcomeKind::Busy, "busy", StartupKindBusy);
        check_outcome(OutcomeKind::Rejected, "rejected", StartupKindRejected);
    }

    #[test]
    fn observation_kinds_map_to_shared_startup_kind_ids_and_keep_raw_labels() {
        check_observation(ObservationKind::Observed, "observed", StartupKindObserved);
        check_observation(
            ObservationKind::Uncertain,
            "uncertain",
            StartupKindUncertain,
        );
        check_observation(ObservationKind::Failed, "failed", StartupKindFailed);
        check_observation(ObservationKind::Busy, "busy", StartupKindBusy);
        check_observation(ObservationKind::Stale, "stale", StartupKindStale);
        check_observation(ObservationKind::Rejected, "rejected", StartupKindRejected);
    }
}
