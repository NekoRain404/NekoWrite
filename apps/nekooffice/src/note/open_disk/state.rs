//! Frozen disk-open state labels and exact user-visible failure copy.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenKind {
    MemoryCopy,
    DiskFile,
    TexFile,
    TexFolder,
    WriterFile,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OpenPhase {
    #[default]
    Idle,
    DialogPending,
    ReadingDisk,
    ReadingProject,
    ReadingWriter,
    ConfirmProject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenDiskError {
    DialogUnavailable,
    PathInvalid,
    Extension,
    TooLarge,
    InvalidText,
    Missing,
    Unsafe,
    UnsafePath,
    ParentMissing,
    ParentNotDirectory,
    Permission,
    Unsupported,
    Changed,
    Failed,
    StateChanged,
    TicketExhausted,
    SequenceExhausted,
    Busy,
    FormatConflict,
    WorkerPanic,
}

impl OpenDiskError {
    pub(crate) const fn message_id(self) -> nekooffice_localization::MessageId {
        use nekooffice_localization::MessageId::*;
        match self {
            Self::DialogUnavailable => NoteDiskDialogUnavailable,
            Self::PathInvalid => NoteDiskPathInvalid,
            Self::Extension => NoteOpenNotMarkdown,
            Self::TooLarge => NoteDiskTooLarge,
            Self::InvalidText => NoteOpenInvalidText,
            Self::Missing => NoteDiskMissing,
            Self::Unsafe => NoteDiskUnsafe,
            Self::UnsafePath => NoteDiskUnsafePath,
            Self::ParentMissing => NoteDiskParentMissing,
            Self::ParentNotDirectory => NoteDiskParentNotDirectory,
            Self::Permission => NoteDiskPermission,
            Self::Unsupported => NoteDiskUnsupported,
            Self::Changed => NoteDiskChanged,
            Self::Failed => NoteOpenUnreadable,
            Self::StateChanged => NoteOpenStateChanged,
            Self::TicketExhausted => NoteOpenTicketExhausted,
            Self::SequenceExhausted => NoteDiskSequenceExhausted,
            Self::Busy => NoteDiskBusy,
            Self::FormatConflict => NoteDiskFormatConflict,
            Self::WorkerPanic => NoteDiskWorkerPanic,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OpenDiskError;
    use nekooffice_localization::MessageId::*;

    #[test]
    fn every_disk_open_error_maps_to_the_frozen_message_id() {
        let cases = [
            (OpenDiskError::DialogUnavailable, NoteDiskDialogUnavailable),
            (OpenDiskError::PathInvalid, NoteDiskPathInvalid),
            (OpenDiskError::Extension, NoteOpenNotMarkdown),
            (OpenDiskError::TooLarge, NoteDiskTooLarge),
            (OpenDiskError::InvalidText, NoteOpenInvalidText),
            (OpenDiskError::Missing, NoteDiskMissing),
            (OpenDiskError::Unsafe, NoteDiskUnsafe),
            (OpenDiskError::UnsafePath, NoteDiskUnsafePath),
            (OpenDiskError::ParentMissing, NoteDiskParentMissing),
            (
                OpenDiskError::ParentNotDirectory,
                NoteDiskParentNotDirectory,
            ),
            (OpenDiskError::Permission, NoteDiskPermission),
            (OpenDiskError::Unsupported, NoteDiskUnsupported),
            (OpenDiskError::Changed, NoteDiskChanged),
            (OpenDiskError::Failed, NoteOpenUnreadable),
            (OpenDiskError::StateChanged, NoteOpenStateChanged),
            (OpenDiskError::TicketExhausted, NoteOpenTicketExhausted),
            (OpenDiskError::SequenceExhausted, NoteDiskSequenceExhausted),
            (OpenDiskError::Busy, NoteDiskBusy),
            (OpenDiskError::FormatConflict, NoteDiskFormatConflict),
            (OpenDiskError::WorkerPanic, NoteDiskWorkerPanic),
        ];
        for (error, expected) in cases {
            assert_eq!(error.message_id(), expected);
        }
    }
}
