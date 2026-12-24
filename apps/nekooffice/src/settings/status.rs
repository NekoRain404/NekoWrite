//! Frozen settings status kinds, exact copy and radio editability matrix.

use nekooffice_localization::MessageId;
use nekooffice_platform::settings::{SettingsField, SettingsFileRefusal, SettingsReadOutcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsStatusKind {
    RootUnavailable,
    Loading,
    Default,
    Loaded,
    Saving,
    Saved,
    Failed,
    Uncertain,
    Corrupt,
    Unsupported,
    Unreadable,
    RootUnsafe,
    RootInvalid,
}

impl SettingsStatusKind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::RootUnavailable => "root-unavailable",
            Self::Loading => "loading",
            Self::Default => "default",
            Self::Loaded => "loaded",
            Self::Saving => "saving",
            Self::Saved => "saved",
            Self::Failed => "failed",
            Self::Uncertain => "uncertain",
            Self::Corrupt => "corrupt",
            Self::Unsupported => "unsupported",
            Self::Unreadable => "unreadable",
            Self::RootUnsafe => "root-unsafe",
            Self::RootInvalid => "root-invalid",
        }
    }

    pub(crate) const fn message_id(self, field: SettingsField) -> Option<MessageId> {
        match self {
            Self::RootUnavailable => Some(MessageId::StatusRootUnavailable),
            Self::Loading => Some(MessageId::StatusLoading),
            Self::Default => Some(MessageId::StatusDefault),
            Self::Loaded => Some(MessageId::StatusLoaded),
            Self::Saving => Some(match field {
                SettingsField::ColorScheme | SettingsField::ThemeId => MessageId::StatusSavingColor,
                SettingsField::Locale => MessageId::StatusSavingLocale,
                _ => return None,
            }),
            Self::Saved => Some(match field {
                SettingsField::ColorScheme | SettingsField::ThemeId => MessageId::StatusSavedColor,
                SettingsField::Locale => MessageId::StatusSavedLocale,
                _ => return None,
            }),
            Self::Failed => Some(match field {
                SettingsField::ColorScheme | SettingsField::ThemeId => MessageId::StatusFailedColor,
                SettingsField::Locale => MessageId::StatusFailedLocale,
                _ => return None,
            }),
            Self::Uncertain => Some(MessageId::StatusUncertain),
            Self::Corrupt => Some(MessageId::StatusCorrupt),
            Self::Unsupported => Some(MessageId::StatusUnsupported),
            Self::Unreadable => Some(MessageId::StatusUnreadable),
            Self::RootUnsafe => Some(MessageId::StatusRootUnsafe),
            Self::RootInvalid => Some(MessageId::StatusRootInvalid),
        }
    }

    pub(crate) const fn editable(self) -> bool {
        matches!(
            self,
            Self::Default | Self::Loaded | Self::Saved | Self::Failed | Self::Saving
        )
    }
}

pub(super) fn read_only_kind(
    outcome: SettingsReadOutcome,
) -> Option<(SettingsStatusKind, bool, bool)> {
    match outcome {
        SettingsReadOutcome::Refused(SettingsFileRefusal::StaleRoot) => {
            Some((SettingsStatusKind::RootInvalid, true, false))
        }
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot) => {
            Some((SettingsStatusKind::RootUnsafe, false, true))
        }
        SettingsReadOutcome::Refused(SettingsFileRefusal::Unsupported) => {
            Some((SettingsStatusKind::Unsupported, false, false))
        }
        SettingsReadOutcome::Refused(_) | SettingsReadOutcome::Indeterminate => {
            Some((SettingsStatusKind::Unreadable, false, false))
        }
        _ => None,
    }
}
