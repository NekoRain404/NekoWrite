//! Stable wire keys for engine startup status messages.

use crate::message_id::MessageId;

pub(super) fn engine_startup_key(id: MessageId) -> Option<&'static str> {
    Some(match id {
        MessageId::EngineStatusTitle => "engine.status.title",
        MessageId::EngineStatusOffice => "engine.status.office",
        MessageId::EngineStatusTex => "engine.status.tex",
        MessageId::EngineStatusWaitingRoot => "engine.status.waiting_root",
        MessageId::EngineStatusChecking => "engine.status.checking",
        MessageId::EngineStatusPackMatched => "engine.status.pack_matched",
        MessageId::EngineStatusMissing => "engine.status.missing",
        MessageId::EngineStatusRootUnavailable => "engine.status.root_unavailable",
        MessageId::EngineStatusRootUnsafe => "engine.status.root_unsafe",
        MessageId::EngineStatusRootPermission => "engine.status.root_permission",
        MessageId::EngineStatusRootUnsupported => "engine.status.root_unsupported",
        MessageId::EngineStatusUnreadable => "engine.status.unreadable",
        MessageId::EngineStatusTooLarge => "engine.status.too_large",
        MessageId::EngineStatusCorrupt => "engine.status.corrupt",
        MessageId::EngineStatusIncompatible => "engine.status.incompatible",
        MessageId::EngineStatusResourceInvalid => "engine.status.resource_invalid",
        MessageId::EngineStatusCancelled => "engine.status.cancelled",
        MessageId::EngineStatusStopped => "engine.status.stopped",
        _ => return None,
    })
}
