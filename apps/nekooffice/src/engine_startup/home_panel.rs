//! Home engine status card rendered outside the Home disabled container.

use nekooffice_localization::MessageId;
use nsh_base::button;
use nsh_core::prelude::*;

use super::model::EngineStartupEntry;
use super::panel_copy;
use super::ui::EngineStartupUi;
use crate::selector::{can_render_static, static_text};
use crate::snapshot::LocaleSnapshot;
use crate::startup_migration::{BORDER, MUTED, PANEL, TEXT};

pub(super) fn action_button(
    ui: EngineStartupUi,
    locale: Signal<LocaleSnapshot>,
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
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&locale.get(), label))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(crate) fn home_panel(ui: EngineStartupUi, locale: Signal<LocaleSnapshot>) -> impl IntoElement {
    let snapshot = ui.snapshot_signal();
    let row_ui = ui;
    view()
        .test_id("engine-status-home")
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&locale.get(), MessageId::EngineStatusTitle))
                .whitespace_normal()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("engine-status-home-title"),
        )
        .child(each(
            move || snapshot.get().entries().to_vec(),
            |entry: &EngineStartupEntry| entry.engine().as_str().to_owned(),
            move |entry, _| {
                let row_id = format!("engine-status-home-{}", entry.get().engine().as_str());
                let status_id = format!(
                    "engine-status-home-{}-status",
                    entry.get().engine().as_str()
                );
                let label_id =
                    format!("engine-status-home-{}-label", entry.get().engine().as_str());
                view()
                    .test_id(&row_id)
                    .flex_col()
                    .min_w(px(0.0))
                    .child(
                        text(move || static_text(&locale.get(), entry.get().label()))
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(TEXT)
                            .test_id(&label_id),
                    )
                    .child(
                        text(move || {
                            let entry = entry.get();
                            let capability = row_ui.capability_for(entry.engine());
                            static_text(
                                &locale.get(),
                                panel_copy::entry_message_id_with_capability(&entry, capability),
                            )
                        })
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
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
                            row_ui,
                            locale,
                            "engine-status-home-cancel",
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
                            row_ui,
                            locale,
                            "engine-status-home-retry",
                            MessageId::StartupRetryCheck,
                            false,
                        )
                    },
                )),
        )
}
