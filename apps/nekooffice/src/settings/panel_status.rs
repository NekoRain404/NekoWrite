//! Small localized status helpers split from the main settings panel.

use nekooffice_appearance::TokenId;
use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::settings::SettingsField;
use nsh_core::prelude::*;

use super::service::SettingsUi;
use super::status::SettingsStatusKind;
use crate::appearance::snapshot_color;
use crate::selector::text_for;

pub(super) fn localized_text(
    ui: SettingsUi,
    test_id: &'static str,
    message: Message,
) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    text(move || text_for(&ui.locale().snapshot_signal().get(), message.clone()))
        .text_size(px(12.0))
        .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
        .test_id(test_id)
}

pub(super) fn locale_status_known(kind: SettingsStatusKind) -> bool {
    matches!(
        kind,
        SettingsStatusKind::Saving
            | SettingsStatusKind::Saved
            | SettingsStatusKind::Failed
            | SettingsStatusKind::RootUnavailable
            | SettingsStatusKind::Corrupt
            | SettingsStatusKind::Unsupported
            | SettingsStatusKind::Unreadable
            | SettingsStatusKind::RootUnsafe
            | SettingsStatusKind::RootInvalid
    )
}

pub(super) fn locale_status_message(kind: SettingsStatusKind) -> Option<MessageId> {
    match kind {
        SettingsStatusKind::Saving | SettingsStatusKind::Saved | SettingsStatusKind::Failed => {
            kind.message_id(SettingsField::Locale)
        }
        SettingsStatusKind::RootUnavailable
        | SettingsStatusKind::Corrupt
        | SettingsStatusKind::Unsupported
        | SettingsStatusKind::Unreadable
        | SettingsStatusKind::RootUnsafe
        | SettingsStatusKind::RootInvalid => Some(MessageId::ReadOnlyScope),
        _ => None,
    }
}
