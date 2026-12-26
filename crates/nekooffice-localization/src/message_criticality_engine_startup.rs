//! Non-critical engine startup status message classification.

use crate::message_id::MessageId;

impl MessageId {
    pub(crate) fn is_non_critical_engine_startup(self) -> bool {
        matches!(
            self,
            Self::EngineStatusTitle
                | Self::EngineStatusOffice
                | Self::EngineStatusTex
                | Self::EngineStatusWaitingRoot
                | Self::EngineStatusChecking
                | Self::EngineStatusPackMatched
                | Self::EngineStatusMissing
                | Self::EngineStatusRootUnavailable
                | Self::EngineStatusRootUnsafe
                | Self::EngineStatusRootPermission
                | Self::EngineStatusRootUnsupported
                | Self::EngineStatusUnreadable
                | Self::EngineStatusTooLarge
                | Self::EngineStatusCorrupt
                | Self::EngineStatusIncompatible
                | Self::EngineStatusResourceInvalid
                | Self::EngineStatusCancelled
                | Self::EngineStatusStopped
        )
    }
}
