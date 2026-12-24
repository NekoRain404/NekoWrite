//! Font selectors: global source, CJK family, role family and default option.
//! These controls only set preview preferences; no document handle is passed.

use nekooffice_appearance::TokenId;
use nekooffice_fonts::{
    Coverage, FontFamily, FontFamilyName, FontField, FontPreferenceState, FontRole, FontSource,
    FontVariant, Monospace,
};
use nekooffice_localization::MessageId;
use nsh_base::{SelectItem, radio, radio_group, select};
use nsh_core::element::SharedString;
use nsh_core::prelude::*;

use super::super::service::SettingsUi;
use crate::appearance::snapshot_color;
use crate::selector::static_text;

#[derive(Clone, Copy)]
pub(super) struct RoleRow {
    pub(super) role: FontRole,
    pub(super) field: FontField,
    pub(super) label: MessageId,
}

pub(super) const ROLES: [RoleRow; 3] = [
    RoleRow {
        role: FontRole::Ui,
        field: FontField::Ui,
        label: MessageId::FontUiRole,
    },
    RoleRow {
        role: FontRole::SourceView,
        field: FontField::SourceView,
        label: MessageId::FontSourceRole,
    },
    RoleRow {
        role: FontRole::EditorView,
        field: FontField::EditorView,
        label: MessageId::FontEditorRole,
    },
];

pub(super) fn localized(ui: SettingsUi, id: MessageId) -> String {
    static_text(&ui.locale().snapshot_signal().get(), id)
}

fn family_title(ui: SettingsUi, family: &FontFamily) -> String {
    let weights = family
        .variants
        .iter()
        .map(|variant: &FontVariant| variant.weight.to_string())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join("/");
    let mono = match family.monospace {
        Monospace::Monospaced => localized(ui, MessageId::FontMonospaced),
        Monospace::Proportional => localized(ui, MessageId::FontProportional),
        Monospace::Unknown => localized(ui, MessageId::FontUnknown),
    };
    let coverage = match family.coverage {
        Coverage::Unverified | Coverage::Declared(_) => localized(ui, MessageId::FontUnverified),
    };
    if weights.is_empty() {
        format!("{} · {mono} · {coverage}", family.name.as_str())
    } else {
        format!("{} · {weights} · {mono} · {coverage}", family.name.as_str())
    }
}

fn family_items(ui: SettingsUi, field: Option<FontField>) -> Vec<SelectItem> {
    let snapshot = ui.font().snapshot_signal().get();
    let preference = ui.font().preference();
    let families = match preference.source {
        FontSource::Bundled => &snapshot.bundled_families,
        FontSource::System => &snapshot.system_families,
    };
    let mut items: Vec<SelectItem> = families
        .iter()
        .map(|family| SelectItem::new(family.name.as_str().to_owned(), family_title(ui, family)))
        .collect();
    let current = match field {
        Some(field) => preference.family(field.role().expect("family field has a role")),
        None => preference.cjk_family.as_ref(),
    };
    if let Some(current) = current {
        let value = current.as_str().to_owned();
        if !items.iter().any(|item| item.value.as_ref() == value) {
            items.push(SelectItem::new(value.clone(), value));
        }
    }
    items
}

pub(super) fn blocked(ui: SettingsUi) -> bool {
    let _ = ui.font().snapshot_signal().get();
    !ui.status.get().editable() || ui.font().preference_state() == FontPreferenceState::FutureSource
}

fn family_select(ui: SettingsUi, field: FontField, label: MessageId) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    let value = move || {
        let _ = ui.font().snapshot_signal().get();
        ui.font()
            .preference()
            .family(field.role().expect("family field has a role"))
            .map(|family| SharedString::from(family.as_str().to_owned()))
    };
    let test_id = match field {
        FontField::Ui => "settings-font-ui-family",
        FontField::SourceView => "settings-font-src-family",
        FontField::EditorView => "settings-font-view-family",
        _ => "settings-font-unused-family",
    };
    let trigger_value = value;
    select()
        .accessibility_label(move || Some(SharedString::from(localized(ui, label))))
        .trigger(
            view()
                .test_id(test_id)
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
                .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
                .child(
                    text(move || {
                        trigger_value()
                            .map(|value| value.to_string())
                            .unwrap_or_else(|| localized(ui, MessageId::FontDefaultOption))
                    })
                    .text_size(px(12.0))
                    .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
                ),
        )
        .disabled(move || blocked(ui))
        .value(value)
        .items(move || {
            let _ = snapshot.get();
            family_items(ui, Some(field))
        })
        .placeholder(move || {
            Some(SharedString::from(localized(
                ui,
                MessageId::FontDefaultOption,
            )))
        })
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value
                && let Ok(family) = FontFamilyName::parse(value.as_str())
            {
                ui.select_role_font(field, Some(family));
            }
        })
        .w(px(260.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
}

pub(super) fn default_option(
    ui: SettingsUi,
    row: RoleRow,
    test_id: &'static str,
) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    let is_default = move || {
        let _ = ui.font().snapshot_signal().get();
        ui.font().preference_state() == FontPreferenceState::Valid
            && ui.font().preference().family(row.role).is_none()
    };
    radio()
        .test_id(test_id)
        .checked(is_default)
        .disabled(move || blocked(ui))
        .on_change(move |checked: &bool| {
            if *checked {
                ui.select_role_font(row.field, None);
            }
        })
        .child(
            text(move || {
                localized(
                    ui,
                    if row.role == FontRole::EditorView {
                        MessageId::FontFollowViewDefault
                    } else {
                        MessageId::FontDefaultOption
                    },
                )
            })
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

pub(super) fn cjk_section(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    let value = move || {
        let _ = ui.font().snapshot_signal().get();
        ui.font()
            .preference()
            .cjk_family
            .map(|family| SharedString::from(family.as_str().to_owned()))
    };
    let trigger_value = value;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            text(move || localized(ui, MessageId::FontCjkTitle))
                .test_id("settings-font-cjk-family-label")
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
        .child(
            radio_group()
                .accessibility_label(move || {
                    Some(SharedString::from(localized(ui, MessageId::FontCjkTitle)))
                })
                .flex_row()
                .gap(px(8.0))
                .child(
                    radio()
                        .test_id("settings-font-cjk-family-default")
                        .checked(move || {
                            let _ = ui.font().snapshot_signal().get();
                            ui.font().preference_state() == FontPreferenceState::Valid
                                && ui.font().preference().cjk_family.is_none()
                        })
                        .disabled(move || blocked(ui))
                        .on_change(move |checked: &bool| {
                            if *checked {
                                ui.select_cjk_font(None);
                            }
                        })
                        .child(
                            text(move || localized(ui, MessageId::FontLocaleDefault)).text_color(
                                move || snapshot_color(&appearance.get(), TokenId::Text),
                            ),
                        ),
                ),
        )
        .child(
            select()
                .accessibility_label(move || {
                    Some(SharedString::from(localized(ui, MessageId::FontCjkTitle)))
                })
                .trigger(
                    view()
                        .test_id("settings-font-cjk-family")
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
                        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
                        .child(
                            text(move || {
                                trigger_value()
                                    .map(|value| value.to_string())
                                    .unwrap_or_else(|| localized(ui, MessageId::FontLocaleDefault))
                            })
                            .text_size(px(12.0))
                            .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
                        ),
                )
                .disabled(move || blocked(ui))
                .value(value)
                .items(move || {
                    let _ = snapshot.get();
                    family_items(ui, None)
                })
                .placeholder(move || {
                    Some(SharedString::from(localized(
                        ui,
                        MessageId::FontLocaleDefault,
                    )))
                })
                .on_change(move |value: &Option<SharedString>| {
                    if let Some(value) = value
                        && let Ok(family) = FontFamilyName::parse(value.as_str())
                    {
                        ui.select_cjk_font(Some(family));
                    }
                })
                .w(px(260.0)),
        )
}

pub(super) fn cjk_applied(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    let value = move || {
        let snapshot = snapshot.get();
        let locale = ui.locale().snapshot_signal().get();
        let message = match snapshot.cjk.applied.family() {
            Some(family) => nekooffice_localization::Message::with_text(
                MessageId::FontCjkAppliedFamily,
                "family",
                family.as_str().to_owned(),
            ),
            None => nekooffice_localization::Message::new(MessageId::FontCjkAppliedPlatform),
        };
        crate::selector::text_for(&locale, message)
    };
    text(value)
        .test_id("settings-font-cjk-applied")
        .text_size(px(11.0))
        .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
}

pub(super) fn family_control(
    ui: SettingsUi,
    row: RoleRow,
    test_id: &'static str,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            text(move || localized(ui, row.label))
                .test_id(match row.role {
                    FontRole::Ui => "settings-font-ui-label",
                    FontRole::SourceView => "settings-font-src-label",
                    FontRole::EditorView => "settings-font-view-label",
                })
                .text_color(move || {
                    snapshot_color(&ui.appearance().snapshot_signal().get(), TokenId::Text)
                }),
        )
        .child(
            radio_group()
                .accessibility_label(move || Some(SharedString::from(localized(ui, row.label))))
                .flex_col()
                .gap(px(2.0))
                .child(default_option(ui, row, test_id)),
        )
        .child(family_select(ui, row.field, row.label))
}
