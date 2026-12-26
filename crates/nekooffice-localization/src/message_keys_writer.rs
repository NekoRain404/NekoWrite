//! Stable wire keys for Writer preview and copy messages.

use crate::message_id::MessageId;

pub(super) fn writer_key(id: MessageId) -> Option<&'static str> {
    Some(match id {
        MessageId::HomeOpenWriter => "home.open_writer",
        MessageId::WriterOpenPending => "writer.open.pending",
        MessageId::WriterOpenReading => "writer.open.reading",
        MessageId::WriterOpenCancelled => "writer.open.cancelled",
        MessageId::WriterOpenUnsupported => "writer.open.unsupported",
        MessageId::WriterOpenTooLarge => "writer.open.too_large",
        MessageId::WriterOpenInvalid => "writer.open.invalid",
        MessageId::WriterOpenPasswordProtected => "writer.open.password_protected",
        MessageId::WriterOpenStateChanged => "writer.open.state_changed",
        MessageId::WriterOpenExhausted => "writer.open.exhausted",
        MessageId::WriterOpenFailed => "writer.open.failed",
        MessageId::WriterOpenLimitReached => "writer.open.limit_reached",
        MessageId::WriterPreviewBadge => "writer.preview.badge",
        MessageId::WriterPreviewNotice => "writer.preview.notice",
        MessageId::WriterPreviewTruncated => "writer.preview.truncated",
        MessageId::WriterCopy => "writer.copy.action",
        MessageId::WriterCopyPending => "writer.copy.pending",
        MessageId::WriterCopyRunning => "writer.copy.running",
        MessageId::WriterCopySaved => "writer.copy.saved",
        MessageId::WriterCopyCancelled => "writer.copy.cancelled",
        MessageId::WriterCopyExists => "writer.copy.exists",
        MessageId::WriterCopyNotCreated => "writer.copy.not_created",
        MessageId::WriterCopyWrongType => "writer.copy.wrong_type",
        MessageId::WriterCopyUnknown => "writer.copy.unknown",
        MessageId::WriterCopyNotStarted => "writer.copy.not_started",
        MessageId::WriterCopyStale => "writer.copy.stale",
        MessageId::WriterCopyBlocked => "writer.copy.blocked",
        _ => return None,
    })
}
