//! Honest applied/status/warning copy and static preview placeholders. The
//! preview never calls font_family or register_font while the capability gate
//! is false.

use nekooffice_appearance::TokenId;
use nekooffice_fonts::{
    AppliedFont, FontKind, FontNotice, FontRoleResolution, FontSnapshot, FontSource, ScanState,
};
use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::super::service::SettingsUi;
use super::super::status::SettingsStatusKind;
use super::controls::{RoleRow, localized};
use crate::appearance::snapshot_color;
use crate::fonts::SYSTEM_PREVIEW_VERIFIED;
use crate::selector::{text_for, text_for as render};

pub(super) fn applied_line(ui: SettingsUi, resolution: &FontRoleResolution) -> String {
    let locale = ui.locale().snapshot_signal().get();
    let requested = resolution.requested.as_ref();
    if resolution.kind == FontKind::FallbackBundled
        && let (Some(requested), Some(fallback)) = (requested, resolution.applied.family())
    {
        return render(
            &locale,
            Message::with_texts(
                MessageId::FontFallbackBundled,
                &[
                    ("family", requested.as_str()),
                    ("fallback", fallback.as_str()),
                ],
            ),
        );
    }
    if resolution.kind == FontKind::FallbackPlatform
        && let Some(requested) = requested
    {
        return render(
            &locale,
            Message::with_text(
                MessageId::FontFallbackPlatform,
                "family",
                requested.as_str().to_owned(),
            ),
        );
    }
    let message = match &resolution.applied {
        AppliedFont::PlatformDefault => Message::new(MessageId::FontUsingPlatform),
        AppliedFont::Default { family, .. } => Message::with_text(
            MessageId::FontUsingDefault,
            "family",
            family.as_str().to_owned(),
        ),
        AppliedFont::Selected { family, .. } => Message::with_text(
            MessageId::FontUsingSelected,
            "family",
            family.as_str().to_owned(),
        ),
    };
    text_for(&locale, message)
}

pub(super) fn role_applied(ui: SettingsUi, row: RoleRow) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    text(move || applied_line(ui, snapshot.get().role(row.role)))
        .test_id(match row.role {
            nekooffice_fonts::FontRole::Ui => "settings-font-ui-applied",
            nekooffice_fonts::FontRole::SourceView => "settings-font-src-applied",
            nekooffice_fonts::FontRole::EditorView => "settings-font-view-applied",
        })
        .text_size(px(11.0))
        .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
}

pub(super) fn status_message(ui: SettingsUi, snapshot: &FontSnapshot) -> Option<String> {
    let kind = ui.font_status.get();
    let message = match kind {
        SettingsStatusKind::Saving => Some(MessageId::FontSaving),
        SettingsStatusKind::Failed => Some(MessageId::FontSavedSession),
        SettingsStatusKind::Uncertain => Some(MessageId::FontSaveUncertain),
        SettingsStatusKind::RootUnavailable
        | SettingsStatusKind::Corrupt
        | SettingsStatusKind::Unsupported
        | SettingsStatusKind::Unreadable
        | SettingsStatusKind::RootUnsafe
        | SettingsStatusKind::RootInvalid => Some(MessageId::ReadOnlyScope),
        _ => None,
    };
    if let Some(message) = message {
        return Some(text_for(
            &ui.locale().snapshot_signal().get(),
            Message::new(message),
        ));
    }
    if ui.font().preference().source != FontSource::System {
        return (kind == SettingsStatusKind::Saved).then(|| {
            text_for(
                &ui.locale().snapshot_signal().get(),
                Message::new(MessageId::FontSaved),
            )
        });
    }
    let locale = ui.locale().snapshot_signal().get();
    let id = match snapshot.system_scan {
        ScanState::Unloaded => Some(MessageId::FontSystemNotLoaded),
        ScanState::Loading => Some(MessageId::FontLoadingSystem),
        ScanState::Failed { kept_last_verified } => Some(
            if kept_last_verified && !snapshot.system_families.is_empty() {
                MessageId::FontScanFailedKeeping
            } else {
                MessageId::FontScanFailed
            },
        ),
        ScanState::Loaded if snapshot.system_families.is_empty() => {
            Some(MessageId::FontNoSystemFonts)
        }
        ScanState::Loaded if !snapshot.checking_families.is_empty() => {
            return Some(text_for(
                &locale,
                Message::with_text(
                    MessageId::FontCheckingFamily,
                    "family",
                    snapshot.checking_families[0].as_str().to_owned(),
                ),
            ));
        }
        ScanState::Loaded if snapshot.notices.contains(&FontNotice::VerificationFailed) => {
            Some(MessageId::FontVerifyFailed)
        }
        ScanState::Loaded => None,
    };
    if let Some(id) = id {
        return Some(render(&locale, Message::new(id)));
    }
    (kind == SettingsStatusKind::Saved).then(|| render(&locale, Message::new(MessageId::FontSaved)))
}

pub(super) fn warning_text(ui: SettingsUi, snapshot: &FontSnapshot) -> String {
    let locale = ui.locale().snapshot_signal().get();
    let mut lines = Vec::new();
    if snapshot.bundled_not_packaged {
        lines.push(render(
            &locale,
            Message::new(MessageId::FontBundledNotPackaged),
        ));
    }
    if snapshot.bundled_invalid {
        lines.push(render(
            &locale,
            Message::new(MessageId::FontBundledCatalogInvalid),
        ));
    }
    for notice in &snapshot.notices {
        match notice {
            FontNotice::InvalidPreference => lines.push(render(
                &locale,
                Message::new(MessageId::FontInvalidPreference),
            )),
            FontNotice::FutureSource => {
                lines.push(render(&locale, Message::new(MessageId::FontFutureSource)))
            }
            FontNotice::SystemScanFailed { .. } => lines.push(render(
                &locale,
                Message::new(if snapshot.system_families.is_empty() {
                    MessageId::FontScanFailed
                } else {
                    MessageId::FontScanFailedKeeping
                }),
            )),
            FontNotice::VerificationFailed => {
                lines.push(render(&locale, Message::new(MessageId::FontVerifyFailed)))
            }
            FontNotice::FallbackBundled {
                requested,
                fallback,
            } => lines.push(render(
                &locale,
                Message::with_texts(
                    MessageId::FontFallbackBundled,
                    &[
                        ("family", requested.as_str()),
                        ("fallback", fallback.as_str()),
                    ],
                ),
            )),
            FontNotice::FallbackPlatform { requested } => lines.push(render(
                &locale,
                Message::with_text(
                    MessageId::FontFallbackPlatform,
                    "family",
                    requested.as_str().to_owned(),
                ),
            )),
            _ => {}
        }
    }
    lines.sort();
    lines.dedup();
    lines.join("\n")
}

pub(super) fn preview(ui: SettingsUi, row: RoleRow) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    let value = move || {
        let snapshot = snapshot.get();
        if SYSTEM_PREVIEW_VERIFIED && snapshot.role(row.role).applied.family().is_some() {
            // Capability remains false until a controlled two-family native
            // probe passes; never pass the family to font_family here.
            localized(ui, MessageId::FontPreviewUnavailable)
        } else {
            localized(ui, MessageId::FontPreviewUnavailable)
        }
    };
    text(value)
        .test_id(match row.role {
            nekooffice_fonts::FontRole::Ui => "settings-font-preview-ui",
            nekooffice_fonts::FontRole::SourceView => "settings-font-preview-src",
            nekooffice_fonts::FontRole::EditorView => "settings-font-preview-view",
        })
        .text_size(px(12.0))
        .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
}
