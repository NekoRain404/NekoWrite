//! Frozen status-to-message mapping for engine startup UI.

use nekooffice_engine_pack::{ManifestDecodeError, ManifestError, ResourceValidationFailure};
use nekooffice_localization::MessageId;

use super::model::{
    EngineCapabilityState, EngineDisabledReason, EnginePackStatus, EngineRootFailure,
    EngineStartupEntry, EngineStartupFailure,
};

pub(super) fn root_failure_message(failure: EngineRootFailure) -> MessageId {
    match failure {
        EngineRootFailure::Missing | EngineRootFailure::NotDirectory => {
            MessageId::EngineStatusMissing
        }
        EngineRootFailure::UnsafePath => MessageId::EngineStatusRootUnsafe,
        EngineRootFailure::PermissionDenied => MessageId::EngineStatusRootPermission,
        EngineRootFailure::Unsupported => MessageId::EngineStatusRootUnsupported,
        EngineRootFailure::InvalidRoot
        | EngineRootFailure::NoManifests
        | EngineRootFailure::DuplicateEngine
        | EngineRootFailure::Unavailable => MessageId::EngineStatusRootUnavailable,
    }
}

pub(super) fn manifest_invalid_message(error: &ManifestDecodeError) -> MessageId {
    match error {
        ManifestDecodeError::TooLarge { .. } => MessageId::EngineStatusTooLarge,
        ManifestDecodeError::UnsupportedSchema { .. } => MessageId::EngineStatusIncompatible,
        ManifestDecodeError::InvalidUtf8 | ManifestDecodeError::InvalidJson => {
            MessageId::EngineStatusCorrupt
        }
        ManifestDecodeError::Validation(ManifestError::TooLargeEncoding { .. }) => {
            MessageId::EngineStatusTooLarge
        }
        ManifestDecodeError::Validation(_) => MessageId::EngineStatusCorrupt,
    }
}

pub(super) fn failure_message(failure: &EngineStartupFailure) -> MessageId {
    match failure {
        EngineStartupFailure::Root(root) => root_failure_message(*root),
        EngineStartupFailure::DiscoveryMissing => MessageId::EngineStatusMissing,
        EngineStartupFailure::DiscoveryUnreadable => MessageId::EngineStatusUnreadable,
        EngineStartupFailure::DiscoveryTooLarge { .. } => MessageId::EngineStatusTooLarge,
        EngineStartupFailure::ManifestInvalid(error) => manifest_invalid_message(error),
        EngineStartupFailure::Incompatible(_) => MessageId::EngineStatusIncompatible,
        EngineStartupFailure::ResourcesInvalid(failure) => match failure {
            ResourceValidationFailure::Missing { .. } => MessageId::EngineStatusMissing,
            ResourceValidationFailure::Unreadable { .. } => MessageId::EngineStatusUnreadable,
            ResourceValidationFailure::Rejected { .. }
            | ResourceValidationFailure::SizeMismatch { .. }
            | ResourceValidationFailure::DigestMismatch { .. } => {
                MessageId::EngineStatusResourceInvalid
            }
        },
        EngineStartupFailure::Stopped | EngineStartupFailure::Exhausted => {
            MessageId::EngineStatusStopped
        }
    }
}

pub(super) fn capability_message_id(
    capability: EngineCapabilityState,
    status: &EnginePackStatus,
) -> MessageId {
    let EngineCapabilityState::Disabled(reason) = capability;
    match reason {
        EngineDisabledReason::WaitingForDataRoot => MessageId::EngineStatusWaitingRoot,
        EngineDisabledReason::Checking => MessageId::EngineStatusChecking,
        EngineDisabledReason::Cancelled => MessageId::EngineStatusCancelled,
        EngineDisabledReason::HandshakeUnavailable => MessageId::EngineStatusPackMatched,
        EngineDisabledReason::CheckStopped => MessageId::EngineStatusStopped,
        EngineDisabledReason::PackInvalid => match status {
            EnginePackStatus::Failed { failure, .. } => failure_message(failure),
            _ => MessageId::EngineStatusStopped,
        },
        EngineDisabledReason::Unconfigured => match status {
            EnginePackStatus::Failed { failure, .. } => failure_message(failure),
            _ => MessageId::EngineStatusRootUnavailable,
        },
    }
}

pub(super) fn entry_message_id_with_capability(
    entry: &EngineStartupEntry,
    capability: EngineCapabilityState,
) -> MessageId {
    capability_message_id(capability, entry.status())
}

#[cfg(test)]
pub(super) fn entry_message_id(entry: &EngineStartupEntry) -> MessageId {
    entry_message_id_with_capability(entry, entry.capability())
}
