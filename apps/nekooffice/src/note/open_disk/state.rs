//! Frozen disk-open state labels and exact user-visible failure copy.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenKind {
    MemoryCopy,
    DiskFile,
    TexFile,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OpenPhase {
    #[default]
    Idle,
    DialogPending,
    ReadingDisk,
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
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::DialogUnavailable => "The file dialog is unavailable; no tab was added.",
            Self::PathInvalid => {
                "The selected path cannot be used as a Markdown file; no tab was opened."
            }
            Self::Extension => "The selected file is not a .md or .mdx file; no tab was opened.",
            Self::TooLarge => {
                "The selected file is larger than the 8 MiB open limit; no tab was opened."
            }
            Self::InvalidText => "The selected file is not valid UTF-8 text; no tab was opened.",
            Self::Missing => "The selected file no longer exists; no tab was opened.",
            Self::Unsafe => {
                "The selected path is not a safe regular file; it was not opened and no tab was added."
            }
            Self::UnsafePath => {
                "The selected path contains a symlink; it was not followed and no tab was opened."
            }
            Self::ParentMissing => {
                "The selected file's folder no longer exists; no tab was opened."
            }
            Self::ParentNotDirectory => {
                "The selected file's parent is not a directory; no tab was opened."
            }
            Self::Permission => {
                "The selected file could not be read: permission denied; no tab was opened."
            }
            Self::Unsupported => {
                "This system cannot safely open the selected file; no fallback was attempted and no tab was opened."
            }
            Self::Changed => {
                "The selected file changed while it was being read; no tab was opened. Reopen it to try again."
            }
            Self::Failed => "The selected file could not be read; no tab was opened.",
            Self::StateChanged => {
                "The file was not opened because the window state changed; no tab was added."
            }
            Self::TicketExhausted => {
                "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened."
            }
            Self::SequenceExhausted => {
                "Could not open a new file tab: the in-memory document sequence is exhausted."
            }
            Self::Busy => "Another file operation is still finishing; no tab was opened.",
            Self::FormatConflict => {
                "The selected file is already open as a different Markdown format; no tab was added."
            }
            Self::WorkerPanic => "The file open worker stopped unexpectedly; no tab was added.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OpenDiskError;

    #[test]
    fn every_disk_open_error_message_is_exact() {
        let cases = [
            (
                OpenDiskError::DialogUnavailable,
                "The file dialog is unavailable; no tab was added.",
            ),
            (
                OpenDiskError::PathInvalid,
                "The selected path cannot be used as a Markdown file; no tab was opened.",
            ),
            (
                OpenDiskError::Extension,
                "The selected file is not a .md or .mdx file; no tab was opened.",
            ),
            (
                OpenDiskError::TooLarge,
                "The selected file is larger than the 8 MiB open limit; no tab was opened.",
            ),
            (
                OpenDiskError::InvalidText,
                "The selected file is not valid UTF-8 text; no tab was opened.",
            ),
            (
                OpenDiskError::Missing,
                "The selected file no longer exists; no tab was opened.",
            ),
            (
                OpenDiskError::Unsafe,
                "The selected path is not a safe regular file; it was not opened and no tab was added.",
            ),
            (
                OpenDiskError::UnsafePath,
                "The selected path contains a symlink; it was not followed and no tab was opened.",
            ),
            (
                OpenDiskError::ParentMissing,
                "The selected file's folder no longer exists; no tab was opened.",
            ),
            (
                OpenDiskError::ParentNotDirectory,
                "The selected file's parent is not a directory; no tab was opened.",
            ),
            (
                OpenDiskError::Permission,
                "The selected file could not be read: permission denied; no tab was opened.",
            ),
            (
                OpenDiskError::Unsupported,
                "This system cannot safely open the selected file; no fallback was attempted and no tab was opened.",
            ),
            (
                OpenDiskError::Changed,
                "The selected file changed while it was being read; no tab was opened. Reopen it to try again.",
            ),
            (
                OpenDiskError::Failed,
                "The selected file could not be read; no tab was opened.",
            ),
            (
                OpenDiskError::StateChanged,
                "The file was not opened because the window state changed; no tab was added.",
            ),
            (
                OpenDiskError::TicketExhausted,
                "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.",
            ),
            (
                OpenDiskError::SequenceExhausted,
                "Could not open a new file tab: the in-memory document sequence is exhausted.",
            ),
            (
                OpenDiskError::Busy,
                "Another file operation is still finishing; no tab was opened.",
            ),
            (
                OpenDiskError::FormatConflict,
                "The selected file is already open as a different Markdown format; no tab was added.",
            ),
            (
                OpenDiskError::WorkerPanic,
                "The file open worker stopped unexpectedly; no tab was added.",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.message(), expected);
        }
    }
}
