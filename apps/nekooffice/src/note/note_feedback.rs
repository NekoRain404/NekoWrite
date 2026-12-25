//! Structured close-block feedback: views resolve these IDs at display time.

use nekooffice_docs::CloseBlock;
use nekooffice_localization::MessageId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseBlocked {
    SaveInFlight,
    ReconcileLocked,
    InputPending,
    DocumentChanged,
    WindowRecheckFailed,
    NoSaveTarget,
    Other,
    RestoreInFlight,
}

impl CloseBlocked {
    pub(crate) const fn message(self) -> MessageId {
        match self {
            Self::SaveInFlight => MessageId::NoteCloseBlockedSaveInFlight,
            Self::ReconcileLocked => MessageId::NoteCloseBlockedReconcile,
            Self::InputPending => MessageId::NoteInputPending,
            Self::DocumentChanged => MessageId::NoteCloseBlockedChanged,
            Self::WindowRecheckFailed => MessageId::NoteCloseBlockedWindowChanged,
            Self::NoSaveTarget => MessageId::NoteCloseSaveReasonTargetless,
            Self::Other => MessageId::NoteCloseBlockedOther,
            Self::RestoreInFlight => MessageId::NoteCloseBlockedRestore,
        }
    }
}

pub(crate) fn close_blocked_reason(block: &CloseBlock) -> CloseBlocked {
    match block {
        CloseBlock::Changed(_) => CloseBlocked::DocumentChanged,
        CloseBlock::WindowRecheckFailed => CloseBlocked::WindowRecheckFailed,
        CloseBlock::InputPending(_) => CloseBlocked::InputPending,
        CloseBlock::NoSaveTarget(_) => CloseBlocked::NoSaveTarget,
        CloseBlock::SaveInFlight(_) => CloseBlocked::SaveInFlight,
        CloseBlock::ReconcileLocked(_) => CloseBlocked::ReconcileLocked,
        CloseBlock::NoSuchTab
        | CloseBlock::SaveFailed(_)
        | CloseBlock::SaveCancelled(_)
        | CloseBlock::StillDirty(_)
        | CloseBlock::IdentityExhausted => CloseBlocked::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteKind, NoteSeed, NoteSession};
    use nekooffice_docs::OpenId;

    fn open_id() -> OpenId {
        NoteSession::new(NoteSeed::default())
            .new_note(NoteKind::Md)
            .expect("open")
    }

    #[test]
    fn every_close_block_variant_maps_to_exact_feedback_and_message() {
        let open = open_id();
        let cases = [
            (
                CloseBlock::Changed(open),
                CloseBlocked::DocumentChanged,
                MessageId::NoteCloseBlockedChanged,
            ),
            (
                CloseBlock::WindowRecheckFailed,
                CloseBlocked::WindowRecheckFailed,
                MessageId::NoteCloseBlockedWindowChanged,
            ),
            (
                CloseBlock::InputPending(open),
                CloseBlocked::InputPending,
                MessageId::NoteInputPending,
            ),
            (
                CloseBlock::NoSaveTarget(open),
                CloseBlocked::NoSaveTarget,
                MessageId::NoteCloseSaveReasonTargetless,
            ),
            (
                CloseBlock::SaveInFlight(open),
                CloseBlocked::SaveInFlight,
                MessageId::NoteCloseBlockedSaveInFlight,
            ),
            (
                CloseBlock::ReconcileLocked(open),
                CloseBlocked::ReconcileLocked,
                MessageId::NoteCloseBlockedReconcile,
            ),
            (
                CloseBlock::NoSuchTab,
                CloseBlocked::Other,
                MessageId::NoteCloseBlockedOther,
            ),
            (
                CloseBlock::SaveFailed(open),
                CloseBlocked::Other,
                MessageId::NoteCloseBlockedOther,
            ),
            (
                CloseBlock::SaveCancelled(open),
                CloseBlocked::Other,
                MessageId::NoteCloseBlockedOther,
            ),
            (
                CloseBlock::StillDirty(open),
                CloseBlocked::Other,
                MessageId::NoteCloseBlockedOther,
            ),
            (
                CloseBlock::IdentityExhausted,
                CloseBlocked::Other,
                MessageId::NoteCloseBlockedOther,
            ),
        ];
        for (block, expected, message) in cases {
            assert_eq!(close_blocked_reason(&block), expected, "{block:?}");
            assert_eq!(expected.message(), message, "{block:?}");
        }
        assert_eq!(
            CloseBlocked::RestoreInFlight.message(),
            MessageId::NoteCloseBlockedRestore
        );
    }
}
