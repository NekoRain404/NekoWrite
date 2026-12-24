//! Frozen settings status kinds, exact copy and radio editability matrix.

use nekooffice_platform::settings::{SettingsFileRefusal, SettingsReadOutcome};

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

    pub(crate) const fn copy(self) -> &'static str {
        match self {
            Self::RootUnavailable => {
                "Authorize a data folder to change and save the color scheme. Settings are disabled."
            }
            Self::Loading => "Loading saved settings…",
            Self::Default => "Using the default color scheme. Changes will create settings.json.",
            Self::Loaded => "Color scheme loaded from the data folder.",
            Self::Saving => "Saving color scheme…",
            Self::Saved => "Color scheme saved to the data folder.",
            Self::Failed => {
                "Color scheme applied for this session, but it was not saved; this write did not change settings.json."
            }
            Self::Uncertain => {
                "The save result is uncertain; the color scheme applies for this session only. The saved file was not changed again."
            }
            Self::Corrupt => {
                "settings.json is invalid; it was left unchanged. Using the system color scheme in this session; settings are read-only."
            }
            Self::Unsupported => {
                "settings.json uses an unsupported schema; it was left unchanged. Using the system color scheme in this session; settings are read-only."
            }
            Self::Unreadable => {
                "settings.json could not be read safely; it was left unchanged. Using the system color scheme in this session; settings are read-only."
            }
            Self::RootUnsafe => {
                "The data folder permissions are not safe for settings; settings are disabled and the system color scheme is used."
            }
            Self::RootInvalid => {
                "The data folder authorization is no longer current; color scheme reverted to System and settings are read-only."
            }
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
