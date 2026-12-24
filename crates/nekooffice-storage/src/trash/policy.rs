//! Pure crash-recovery decisions. Platform code gathers observations; this
//! table decides only whether it may finish, abort or stop for attention.

use super::model::TrashState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Absent,
    Matches,
    Different,
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryCase {
    Captured,
    RetireIntent {
        source: Presence,
        quarantine: Presence,
    },
    RetireIntentNoQuarantine {
        source: Presence,
    },
    RetireMismatch {
        source: Presence,
        quarantine: Presence,
    },
    RestoreIntent {
        temp: Presence,
    },
    RestorePublishing {
        target: Presence,
        temp: Presence,
    },
    RestorePublished,
    DeleteIntent,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryDecision {
    RemoveUncommittedEntry,
    ContinueRetire,
    MarkRetired,
    AbortRetire,
    DeleteEmptyTempAndDirs,
    MarkPublished,
    FinishRestore,
    FinishDelete,
    NeedsAttention(&'static str),
    None,
}

pub fn decide(case: RecoveryCase) -> RecoveryDecision {
    use RecoveryCase::*;
    use RecoveryDecision::*;
    match case {
        Captured => RemoveUncommittedEntry,
        RetireIntent {
            source: Presence::Matches,
            quarantine: Presence::Absent,
        } => AbortRetire,
        RetireIntent {
            source: Presence::Absent,
            quarantine: Presence::Absent,
        } => MarkRetired,
        RetireIntent {
            quarantine: Presence::Matches,
            ..
        } => ContinueRetire,
        RetireIntent { .. } | RetireIntentNoQuarantine { .. } | RetireMismatch { .. } => {
            NeedsAttention("The source or quarantine copy changed while it was being moved.")
        }
        RestoreIntent {
            temp: Presence::Matches,
        } => DeleteEmptyTempAndDirs,
        RestoreIntent {
            temp: Presence::Absent,
        } => NeedsAttention("The restore temporary file is missing."),
        RestoreIntent { .. } => NeedsAttention("The restore temporary file changed."),
        RestorePublishing {
            target: Presence::Matches,
            ..
        } => MarkPublished,
        RestorePublishing {
            target: Presence::Absent,
            temp: Presence::Matches,
        } => DeleteEmptyTempAndDirs,
        RestorePublishing {
            target: Presence::Absent,
            temp: Presence::Absent,
        } => NeedsAttention("Neither the restored file nor the temporary file exists."),
        RestorePublishing { .. } => {
            NeedsAttention("The restore target does not match what this app published.")
        }
        RestorePublished => FinishRestore,
        DeleteIntent => FinishDelete,
        Deleted => None,
    }
}

pub fn is_actionable(state: TrashState) -> bool {
    matches!(state, TrashState::Retired)
}
