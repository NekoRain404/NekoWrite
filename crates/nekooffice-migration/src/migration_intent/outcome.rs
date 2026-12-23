//! Finite service outcomes and their frozen presentation classification.
//!
//! `title` and `message` are the single source for the confirmation result
//! surface. Only publish-after paths use "not confirmed / may or may not
//! exist" wording; zero-write paths state that this attempt created no marker.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationIntentOutcome {
    Recorded,
    ExistingMatching,
    ExistingDifferent,
    ExistingInvalid,
    NotPublishedCancelled,
    NotPublishedOther,
    SlotBaseMissing,
    SlotBaseNotDirectory,
    SlotUnsafePath,
    SlotNotRegular,
    SlotOversized,
    SlotPermissionDenied,
    SlotUnsupported,
    SlotUnavailable,
    Unconfirmed,
    UnconfirmedChanged,
    WorkerFailed,
    MalformedResult,
    Busy,
    Stale,
    TicketExhausted,
    EpochExhausted,
}

impl MigrationIntentOutcome {
    /// True only for the single fully confirmed create; existing matching
    /// markers and every uncertain outcome stay false.
    pub fn is_recorded(self) -> bool {
        matches!(self, Self::Recorded)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Recorded => "Migration intent recorded",
            Self::ExistingMatching => "Migration intent already recorded",
            Self::Unconfirmed
            | Self::UnconfirmedChanged
            | Self::WorkerFailed
            | Self::MalformedResult => "Migration intent not confirmed",
            _ => "Migration intent not recorded",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Recorded => {
                "A pending migration intent marker was recorded. No data has been copied, no folder has been verified, and no migration has started. Reconciliation is required before any migration."
            }
            Self::ExistingMatching => {
                "A matching pending migration intent marker already exists. Nothing was overwritten; reconciliation is required."
            }
            Self::ExistingDifferent => {
                "A different pending migration intent marker already exists. Nothing was overwritten; reconciliation is required."
            }
            Self::ExistingInvalid => {
                "An existing pending migration intent marker is invalid, unsupported, or unreadable. Nothing was overwritten; reconciliation is required."
            }
            Self::NotPublishedCancelled => {
                "Recording was cancelled before the marker was published. This attempt did not create a marker."
            }
            Self::NotPublishedOther => {
                "The marker could not be recorded. This attempt did not create a marker."
            }
            Self::SlotBaseMissing => {
                "The marker location no longer exists. No marker was created by this attempt."
            }
            Self::SlotBaseNotDirectory => {
                "The marker location is not a directory. No marker was created by this attempt."
            }
            Self::SlotUnsafePath => {
                "The marker location is a symlink or contains a symlink; it was not followed. No marker was created by this attempt."
            }
            Self::SlotNotRegular | Self::SlotOversized => {
                "The marker target could not be safely verified. No marker was created by this attempt."
            }
            Self::SlotPermissionDenied => {
                "The marker location could not be opened: permission denied. No marker was created by this attempt."
            }
            Self::SlotUnsupported => {
                "The required safe marker open is not supported here; no fallback was attempted. No marker was created by this attempt."
            }
            Self::SlotUnavailable => {
                "The marker location could not be opened because of an operating-system error. No marker was created by this attempt."
            }
            Self::Unconfirmed => {
                "The pending migration intent marker could not be confirmed. It may or may not exist. Do not retry blindly; re-check data locations and reconcile."
            }
            Self::UnconfirmedChanged => {
                "The pending migration intent marker changed after it was written. It was not confirmed. Re-check data locations and reconcile."
            }
            Self::WorkerFailed => {
                "The intent worker stopped unexpectedly. The marker may or may not exist; re-check data locations and reconcile."
            }
            Self::MalformedResult => {
                "The marker result was malformed and was rejected. Re-check data locations and reconcile."
            }
            Self::Busy => {
                "The previous operation is still finishing; no marker was created. Retry after it returns."
            }
            Self::Stale => {
                "The checked data locations are no longer current; re-run Check data locations. No marker was created."
            }
            Self::TicketExhausted | Self::EpochExhausted => {
                "Could not start recording because the in-memory ticket is exhausted. No marker was created."
            }
        }
    }
}
