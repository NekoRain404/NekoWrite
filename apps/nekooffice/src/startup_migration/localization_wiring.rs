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
use crate::snapshot::LocaleSnapshot;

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
        .disabled(move || panel_button_disabled(&locale.snapshot_signal().get(), label))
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

pub(in crate::startup_migration) fn localized_panel_button(
    locale: LocaleService,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .disabled(move || panel_button_disabled(&locale.snapshot_signal().get(), label))
        .accessibility_label(move || {
            Some(SharedString::from(static_text(
                &locale.snapshot_signal().get(),
                label,
            )))
        })
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&locale.snapshot_signal().get(), label))
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(in crate::startup_migration) fn localized_panel_button_enabled_on_missing(
    locale: LocaleService,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    panel_button_enabled_on_missing(locale.snapshot_signal(), test_id, label, on_press)
}

fn panel_button_enabled_on_missing(
    snapshot: Signal<LocaleSnapshot>,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    // Missing critical Close copy must not trap running/outcome panels that
    // only offer Close; keep the original callback enabled like legacy buttons.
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

pub(in crate::startup_migration) fn panel_button_disabled(
    snapshot: &LocaleSnapshot,
    label: MessageId,
) -> bool {
    !can_render_static(snapshot, label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selector::text_for;
    use crate::snapshot::LocaleGeneration;
    use crate::startup_migration::verified_root_panel::action_button;
    use nekooffice_localization::builtin::builtin_catalogs;
    use nekooffice_localization::{
        Catalog, CatalogSet, LanguageTag, LocalePreference, Message, RawMessage, RenderError,
    };
    use nsh_core::element::{Component, NoEvent, Root, Scope};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    fn legacy_startup_ids() -> Vec<MessageId> {
        MessageId::ALL
            .iter()
            .copied()
            .filter(|id| {
                let key = id.key();
                key.starts_with("startup.")
                    && !key.starts_with("startup.pending.")
                    && !key.starts_with("startup.kind.authorized")
                    && !key.starts_with("startup.kind.refused")
                    && !key.starts_with("startup.kind.indeterminate")
                    && !key.starts_with("startup.kind.cancelled")
                    && !key.starts_with("startup.label.")
                    && !key.starts_with("startup.running_note.")
            })
            .collect()
    }

    fn verified_pending_ids() -> Vec<MessageId> {
        MessageId::ALL
            .iter()
            .copied()
            .filter(|id| {
                let key = id.key();
                key.starts_with("verified.")
                    || key.starts_with("startup.pending.")
                    || matches!(
                        id,
                        MessageId::StartupKindAuthorized
                            | MessageId::StartupKindRefused
                            | MessageId::StartupKindIndeterminate
                            | MessageId::StartupKindCancelled
                    )
            })
            .collect()
    }

    fn startup_surface_ids() -> Vec<MessageId> {
        MessageId::ALL
            .iter()
            .copied()
            .filter(|id| {
                let key = id.key();
                key.starts_with("migration_intent.")
                    || key.starts_with("legacy_preview.")
                    || key.starts_with("reconciliation.")
                    || key.starts_with("startup.label.")
                    || key.starts_with("startup.running_note.")
            })
            .collect()
    }

    fn data_location_ids() -> Vec<MessageId> {
        MessageId::ALL
            .iter()
            .copied()
            .filter(|id| id.key().starts_with("data_location."))
            .collect()
    }

    fn snapshot_without_entries() -> LocaleSnapshot {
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

    fn sample_message(id: MessageId) -> Message {
        match id.argument_names() {
            [] => Message::new(id),
            ["count"] => Message::with_text(id, "count", "7"),
            ["id"] => Message::with_text(id, "id", "3"),
            ["format"] => Message::with_text(id, "format", "x"),
            ["version"] => Message::with_text(id, "version", "x"),
            _ => panic!("unexpected args for {id:?}"),
        }
    }

    #[test]
    fn missing_noncritical_labels_placeholder_without_disabling_and_close_is_disabled() {
        let snapshot = snapshot_without_entries();
        for id in [
            MessageId::HomeCheckDataLocations,
            MessageId::DataLocationCheckNote,
            MessageId::DataLocationStatusChecking,
            MessageId::DataLocationStatusAbsent,
            MessageId::DataLocationStatusPresentUnverified,
            MessageId::DataLocationStatusFailed,
            MessageId::DataLocationPreviewLegacy,
            MessageId::DataLocationReviewIntent,
            MessageId::DataLocationRetry,
            MessageId::DataLocationCancel,
        ]
        .into_iter()
        .chain(legacy_startup_ids())
        .chain(verified_pending_ids())
        .chain(startup_surface_ids())
        .chain(data_location_ids())
        {
            assert_eq!(
                snapshot.render(&sample_message(id)),
                Ok("[unavailable]".to_owned()),
                "{id:?}"
            );
            if id.argument_names().is_empty() {
                assert!(!panel_button_disabled(&snapshot, id), "{id:?}");
            }
        }
        assert_eq!(startup_surface_ids().len(), 37);
        assert_eq!(static_text(&snapshot, MessageId::Close), "[unavailable]");
        assert!(panel_button_disabled(&snapshot, MessageId::Close));
        assert!(!panel_button_disabled(
            &snapshot,
            MessageId::DataLocationCancel
        ));
        assert!(matches!(
            snapshot.render(&Message::new(MessageId::Close)),
            Err(RenderError::MissingCritical(MessageId::Close))
        ));
    }

    #[test]
    fn builtin_labels_enable_all_check_panel_buttons() {
        let set = builtin_catalogs().expect("builtins");
        for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
            let resolved = set
                .resolve(&LanguageTag::parse(locale).expect("tag"))
                .expect("resolve");
            let snapshot = LocaleSnapshot::from_resolved(
                LocaleGeneration::initial(),
                LocalePreference::System,
                resolved,
            );
            for id in [
                MessageId::HomeCheckDataLocations,
                MessageId::DataLocationCheckNote,
                MessageId::DataLocationStatusChecking,
                MessageId::DataLocationStatusAbsent,
                MessageId::DataLocationStatusPresentUnverified,
                MessageId::DataLocationStatusFailed,
                MessageId::DataLocationPreviewLegacy,
                MessageId::DataLocationReviewIntent,
                MessageId::DataLocationRetry,
                MessageId::DataLocationCancel,
                MessageId::Close,
            ]
            .into_iter()
            .chain(legacy_startup_ids())
            .chain(verified_pending_ids())
            .chain(startup_surface_ids())
            .chain(data_location_ids())
            {
                let message = sample_message(id);
                assert!(snapshot.render(&message).is_ok(), "{locale} {id:?}");
                if id.argument_names().is_empty() {
                    assert!(!panel_button_disabled(&snapshot, id), "{locale} {id:?}");
                }
            }
        }
    }
    struct VerifiedCloseProbe;

    impl Component for VerifiedCloseProbe {
        type Props = ();
        type Event = NoEvent;

        fn view(_: (), _cx: Scope<NoEvent>) -> impl IntoElement {
            let presses = signal(0usize);
            let snapshot = signal(snapshot_without_entries());
            view()
                .flex_col()
                .child(action_button(
                    "verified-root-close",
                    move || text_for(&snapshot.get(), Message::new(MessageId::Close)),
                    || false,
                    move || presses.update(|count| *count += 1),
                ))
                .child(panel_button_enabled_on_missing(
                    snapshot,
                    "migration-intent-close",
                    MessageId::Close,
                    move || presses.update(|count| *count += 1),
                ))
                .child(text(move || presses.get().to_string()).test_id("verified-close-presses"))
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
    fn missing_close_stays_placeholder_and_verified_action_button_keeps_callback()
    -> Result<(), String> {
        let snapshot = snapshot_without_entries();
        assert_eq!(static_text(&snapshot, MessageId::Close), "[unavailable]");
        assert!(panel_button_disabled(&snapshot, MessageId::Close));
        let mut app = Headless::start(EngineConfig::new(Root::new::<VerifiedCloseProbe>(|| ())))
            .map_err(|error| error.to_string())?;
        app.wait_for("id:verified-root-close")?;
        assert_eq!(node_name(&app, "id:verified-root-close"), "[unavailable]");
        assert!(app.screen().enabled("id:verified-root-close")?);
        app.press("id:verified-root-close")?;
        assert_eq!(node_name(&app, "id:verified-close-presses"), "1");
        assert_eq!(
            node_name(&app, "id:migration-intent-close"),
            "[unavailable]"
        );
        assert!(app.screen().enabled("id:migration-intent-close")?);
        app.press("id:migration-intent-close")?;
        assert_eq!(node_name(&app, "id:verified-close-presses"), "2");
        Ok(())
    }
}
