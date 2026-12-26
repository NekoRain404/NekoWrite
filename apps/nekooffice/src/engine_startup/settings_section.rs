//! Settings engine status section rendered from the shared startup snapshot.

use nekooffice_appearance::TokenId;
use nekooffice_localization::MessageId;
use nsh_base::button;
use nsh_core::prelude::*;

use super::model::EngineStartupEntry;
use super::panel_copy;
use super::ui::EngineStartupUi;
use crate::appearance::snapshot_color;
use crate::selector::{can_render_static, static_text};
use crate::snapshot::LocaleSnapshot;

fn action_button(
    ui: EngineStartupUi,
    locale: Signal<LocaleSnapshot>,
    appearance: Signal<nekooffice_appearance::ThemeSnapshot>,
    test_id: &'static str,
    label: MessageId,
    cancel: bool,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .disabled(move || !can_render_static(&locale.get(), label))
        .on_press(move || {
            if cancel {
                ui.cancel();
            } else {
                ui.retry();
            }
        })
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
        .child(
            text(move || static_text(&locale.get(), label))
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

pub(crate) fn settings_section(
    ui: EngineStartupUi,
    locale: Signal<LocaleSnapshot>,
    appearance: crate::appearance::AppearanceService,
) -> impl IntoElement {
    let snapshot = ui.snapshot_signal();
    let appearance_snapshot = appearance.snapshot_signal();
    view()
        .test_id("engine-status-settings")
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            text(move || static_text(&locale.get(), MessageId::EngineStatusTitle))
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance_snapshot.get(), TokenId::Text))
                .test_id("engine-status-settings-title"),
        )
        .child(each(
            move || snapshot.get().entries().to_vec(),
            |entry: &EngineStartupEntry| entry.engine().as_str().to_owned(),
            move |entry, _| {
                let row_id = format!("engine-status-settings-{}", entry.get().engine().as_str());
                let status_id = format!(
                    "engine-status-settings-{}-status",
                    entry.get().engine().as_str()
                );
                view()
                    .test_id(&row_id)
                    .flex_col()
                    .min_w(px(0.0))
                    .child(
                        text(move || static_text(&locale.get(), entry.get().label()))
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(move || {
                                snapshot_color(&appearance_snapshot.get(), TokenId::Text)
                            }),
                    )
                    .child(
                        text(move || {
                            let entry = entry.get();
                            let capability = entry.capability();
                            static_text(
                                &locale.get(),
                                panel_copy::entry_message_id_with_capability(&entry, capability),
                            )
                        })
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(move || {
                            snapshot_color(&appearance_snapshot.get(), TokenId::Muted)
                        })
                        .test_id(&status_id),
                    )
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(when(
                    move || snapshot.get().is_checking(),
                    move || {
                        action_button(
                            ui,
                            locale,
                            appearance_snapshot,
                            "engine-status-settings-cancel",
                            MessageId::StartupCancelCheck,
                            true,
                        )
                    },
                ))
                .child(when(
                    move || {
                        let snapshot = snapshot.get();
                        snapshot.root_ready() && !snapshot.is_checking()
                    },
                    move || {
                        action_button(
                            ui,
                            locale,
                            appearance_snapshot,
                            "engine-status-settings-retry",
                            MessageId::StartupRetryCheck,
                            false,
                        )
                    },
                )),
        )
}
