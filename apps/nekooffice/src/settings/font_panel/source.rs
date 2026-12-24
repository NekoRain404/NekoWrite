//! Global source radio and CJK family section. Split from role controls to
//! keep each panel file below the review threshold.

use nekooffice_appearance::TokenId;
use nekooffice_fonts::{FontPreferenceState, FontSource};
use nekooffice_localization::MessageId;
use nsh_base::{radio, radio_group};
use nsh_core::element::SharedString;
use nsh_core::prelude::*;

use super::super::service::SettingsUi;
use super::controls::{blocked, cjk_applied, cjk_section, localized};
use crate::appearance::snapshot_color;

fn source_selector(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            text(move || localized(ui, MessageId::FontSourceTitle))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
        .child(
            radio_group()
                .test_id("settings-font-source-group")
                .accessibility_label(move || {
                    Some(SharedString::from(localized(
                        ui,
                        MessageId::FontSourceTitle,
                    )))
                })
                .flex_row()
                .gap(px(12.0))
                .child(
                    radio()
                        .test_id("settings-font-source-bundled")
                        .checked(move || {
                            let _ = snapshot.get();
                            ui.font().preference_state() == FontPreferenceState::Valid
                                && ui.font().preference().source == FontSource::Bundled
                        })
                        .disabled(move || blocked(ui) || !snapshot.get().bundled_available)
                        .on_change(move |checked: &bool| {
                            if *checked {
                                ui.select_font_source(FontSource::Bundled);
                            }
                        })
                        .child(
                            text(move || localized(ui, MessageId::FontSourceBundled)).text_color(
                                move || snapshot_color(&appearance.get(), TokenId::Text),
                            ),
                        ),
                )
                .child(
                    radio()
                        .test_id("settings-font-source-system")
                        .checked(move || {
                            let _ = snapshot.get();
                            ui.font().preference_state() == FontPreferenceState::Valid
                                && ui.font().preference().source == FontSource::System
                        })
                        .disabled(move || blocked(ui))
                        .on_change(move |checked: &bool| {
                            if *checked {
                                ui.select_font_source(FontSource::System);
                            }
                        })
                        .child(
                            text(move || localized(ui, MessageId::FontSourceSystem)).text_color(
                                move || snapshot_color(&appearance.get(), TokenId::Text),
                            ),
                        ),
                ),
        )
}

pub(super) fn source_controls(ui: SettingsUi) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(source_selector(ui))
        .child(cjk_section(ui))
        .child(cjk_applied(ui))
}
