//! Localized text helpers for the FreshRoot creation and observation surfaces.
//! They read the live locale snapshot inside text closures and leave row
//! rendering on the shared English `location_rows_from` path.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::super::discovery::DiscoveryUi;
use super::super::root_creation_result::ObservationView;
use super::super::wiring::localized_panel_button;
use super::super::{BORDER, MUTED, PANEL, TEXT};
use super::surface_text;
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::selector::{static_text, text_for};
use crate::snapshot::LocaleSnapshot;

fn rendered(locale: LocaleService, id: MessageId) -> String {
    text_for(&locale.snapshot_signal().get(), Message::new(id))
}

pub(super) fn escape_button(
    locale: LocaleService,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    escape_button_signal(locale.snapshot_signal(), test_id, label, on_press)
}

fn escape_button_signal(
    snapshot: Signal<LocaleSnapshot>,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    // Missing critical Close copy must never trap creation/observation users:
    // unlike Check's disabling rule, keep the original close callback active.
    button()
        .test_id(test_id)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .accessibility_label(move || Some(SharedString::from(static_text(&snapshot.get(), label))))
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&snapshot.get(), label))
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(super) fn title(
    locale: LocaleService,
    test_id: &'static str,
    id: MessageId,
) -> impl IntoElement {
    text(move || rendered(locale, id))
        .whitespace_normal()
        .text_size(px(18.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(TEXT)
        .test_id(test_id)
}

pub(super) fn body(
    locale: LocaleService,
    test_id: &'static str,
    id: MessageId,
) -> impl IntoElement {
    text(move || rendered(locale, id))
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

pub(super) fn body_message(
    locale: LocaleService,
    test_id: &'static str,
    message: impl Fn() -> Message + 'static,
) -> impl IntoElement {
    text(move || text_for(&locale.snapshot_signal().get(), message()))
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

pub(super) fn muted(
    locale: LocaleService,
    test_id: &'static str,
    id: MessageId,
) -> impl IntoElement {
    text(move || rendered(locale, id))
        .whitespace_normal()
        .text_size(px(12.0))
        .text_color(MUTED)
        .test_id(test_id)
}

pub(super) fn muted_plain(locale: LocaleService, id: MessageId) -> impl IntoElement {
    text(move || rendered(locale, id))
        .whitespace_normal()
        .text_size(px(12.0))
        .text_color(MUTED)
}

pub(super) fn boundary(
    locale: LocaleService,
    test_id: &'static str,
    id: MessageId,
) -> impl IntoElement {
    text(move || rendered(locale, id))
        .whitespace_normal()
        .text_size(px(11.0))
        .text_color(MUTED)
        .test_id(test_id)
}

pub(in crate::startup_migration) fn observation_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
) -> impl IntoElement {
    let view_signal = ui.observation_view();
    let running_view = view_signal;
    let kind_view = view_signal;
    let message_view = view_signal;
    let running_close_ui = ui.clone();
    let close_ui = ui.clone();
    let retry_ui = ui;
    view()
        .test_id("observe-root-panel")
        .flex_col()
        .flex_1()
        .min_h(px(16.0))
        .gap(px(10.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(title(
                        locale,
                        "observe-root-title",
                        MessageId::StartupObserveTitle,
                    ))
                    .child(when(
                        move || matches!(running_view.get(), ObservationView::Running),
                        move || {
                            body(
                                locale,
                                "observe-root-running-message",
                                MessageId::StartupObserveRunningMessage,
                            )
                        },
                    ))
                    .child(when(
                        move || matches!(kind_view.get(), ObservationView::Outcome(_)),
                        move || {
                            view()
                                .flex_col()
                                .gap(px(10.0))
                                .child(body_message(
                                    locale,
                                    "observe-root-result-kind",
                                    move || {
                                        Message::new(match kind_view.get() {
                                            ObservationView::Outcome(outcome) => {
                                                outcome.kind.message_id()
                                            }
                                            _ => MessageId::StartupKindUncertain,
                                        })
                                    },
                                ))
                                .child(surface_text("observe-root-result-message", move || {
                                    match message_view.get() {
                                        ObservationView::Outcome(outcome) => outcome.message,
                                        _ => String::new(),
                                    }
                                }))
                                .child(boundary(
                                    locale,
                                    "observe-root-boundary",
                                    MessageId::StartupObserveBoundary,
                                ))
                        },
                    )),
            ),
        )
        .child(when(
            move || matches!(running_view.get(), ObservationView::Running),
            move || {
                let close = running_close_ui.clone();
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(escape_button(
                        locale,
                        "observe-root-running-close",
                        MessageId::Close,
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ))
            },
        ))
        .child(when(
            move || matches!(kind_view.get(), ObservationView::Outcome(_)),
            move || {
                let retry = retry_ui.clone();
                let close = close_ui.clone();
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(localized_panel_button(
                        locale,
                        "observe-root-retry",
                        MessageId::DataLocationRetry,
                        move || {
                            retry.retry();
                        },
                    ))
                    .child(escape_button(
                        locale,
                        "observe-root-close",
                        MessageId::Close,
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ))
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selector::can_render_static;
    use crate::snapshot::LocaleGeneration;
    use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, LocalePreference, RawMessage};
    use nsh_core::element::{Component, NoEvent, Root, Scope};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    fn missing_close_snapshot() -> LocaleSnapshot {
        let locale = LanguageTag::parse("en").expect("tag");
        let entries: Vec<RawMessage> = MessageId::ALL
            .iter()
            .copied()
            .filter(|id| id.critical() && *id != MessageId::Close)
            .map(|id| {
                let text = if id.argument_names().is_empty() {
                    "x".to_owned()
                } else {
                    id.argument_names()
                        .iter()
                        .map(|name| format!("{{{name}}}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                RawMessage::plain(id, Box::leak(text.into_boxed_str()))
            })
            .collect();
        let set =
            CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).expect("catalog")])
                .expect("catalog set");
        let resolved = set
            .resolve_system_candidates(&[LanguageTag::parse("en").expect("tag")])
            .expect("resolved");
        LocaleSnapshot::from_resolved(
            LocaleGeneration::initial(),
            LocalePreference::System,
            resolved,
        )
    }

    struct EscapeProbe;

    impl Component for EscapeProbe {
        type Props = ();
        type Event = NoEvent;

        fn view(_: (), _cx: Scope<NoEvent>) -> impl IntoElement {
            let presses = signal(0usize);
            let snapshot = signal(missing_close_snapshot());
            view()
                .flex_col()
                .child(escape_button_signal(
                    snapshot,
                    "create-root-close",
                    MessageId::Close,
                    move || presses.update(|count| *count += 1),
                ))
                .child(escape_button_signal(
                    snapshot,
                    "observe-root-running-close",
                    MessageId::Close,
                    move || presses.update(|count| *count += 1),
                ))
                .child(text(move || presses.get().to_string()).test_id("escape-presses"))
        }
    }

    fn node_name(app: &Headless, selector: &str) -> String {
        app.screen()
            .accessibility(Some(selector))
            .expect("selector")
            .map(|node| node.name)
            .unwrap_or_default()
    }

    #[test]
    fn missing_close_keeps_creation_and_observation_escape_buttons_enabled_and_clickable()
    -> Result<(), String> {
        let snapshot = missing_close_snapshot();
        assert_eq!(static_text(&snapshot, MessageId::Close), "[unavailable]");
        assert!(!can_render_static(&snapshot, MessageId::Close));
        let mut app = Headless::start(EngineConfig::new(Root::new::<EscapeProbe>(|| ())))
            .map_err(|error| error.to_string())?;
        app.wait_for("id:create-root-close")?;
        for selector in ["id:create-root-close", "id:observe-root-running-close"] {
            assert_eq!(node_name(&app, selector), "[unavailable]");
            assert!(app.screen().enabled(selector)?, "{selector}");
        }
        app.press("id:create-root-close")?;
        assert_eq!(node_name(&app, "id:escape-presses"), "1");
        app.press("id:observe-root-running-close")?;
        assert_eq!(node_name(&app, "id:escape-presses"), "2");
        Ok(())
    }
}
