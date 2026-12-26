//! Non-critical Writer preview and copy message classification.

use crate::message_id::MessageId;

impl MessageId {
    pub(crate) fn is_non_critical_writer(self) -> bool {
        matches!(
            self,
            Self::HomeOpenWriter
                | Self::WriterOpenPending
                | Self::WriterOpenReading
                | Self::WriterOpenCancelled
                | Self::WriterOpenUnsupported
                | Self::WriterOpenTooLarge
                | Self::WriterOpenInvalid
                | Self::WriterOpenPasswordProtected
                | Self::WriterOpenStateChanged
                | Self::WriterOpenExhausted
                | Self::WriterOpenFailed
                | Self::WriterOpenLimitReached
                | Self::WriterPreviewBadge
                | Self::WriterPreviewNotice
                | Self::WriterPreviewTruncated
                | Self::WriterCopy
                | Self::WriterCopyPending
                | Self::WriterCopyRunning
                | Self::WriterCopySaved
                | Self::WriterCopyCancelled
                | Self::WriterCopyExists
                | Self::WriterCopyNotCreated
                | Self::WriterCopyWrongType
                | Self::WriterCopyUnknown
                | Self::WriterCopyNotStarted
                | Self::WriterCopyStale
                | Self::WriterCopyBlocked
        )
    }
}
