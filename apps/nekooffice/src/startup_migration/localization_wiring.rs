//! Localization composition helpers, split from the main app wiring to keep
//! both files within the line budget.

use std::sync::Arc;

use nekooffice_localization::MessageId;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_base::button;
use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;

use super::{BORDER, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::selector::{can_render_static, static_text};

pub(super) fn system_locale_port(props: &crate::AppProps) -> Arc<dyn SystemLocalePort> {
    props
        .system_locale
        .clone()
        .unwrap_or_else(|| Arc::new(nekooffice_platform::LinuxSystemLocalePort::new()))
}

pub(super) fn bind_foreground(locale: LocaleService) {
    let lifetime = locale;
    cleanup(move || lifetime.dispose());
    let previously_active = signal(matches!(lifecycle(), Lifecycle::Active));
    effect(move || {
        let active = matches!(lifecycle(), Lifecycle::Active);
        if active && !previously_active.get() {
            locale.refresh_manual();
        }
        if previously_active.get() != active {
            previously_active.set(active);
        }
    });
}

pub(super) fn localized_button(
    locale: LocaleService,
    test_id: &'static str,
    label: MessageId,
    element_ref: &ElementRef,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .element_ref(element_ref)
        .disabled(move || !can_render_static(&locale.snapshot_signal().get(), label))
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&locale.snapshot_signal().get(), label))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}
