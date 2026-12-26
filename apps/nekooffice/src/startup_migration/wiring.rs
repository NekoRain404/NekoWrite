//! App root construction wiring extracted from `startup_migration.rs` to keep
//! the shared module within its line budget.

use std::rc::Rc;

use super::verified_root_result::VerifiedRootPresentation;
use super::*;

#[path = "fonts_wiring.rs"]
mod fonts_wiring;
#[path = "localization_wiring.rs"]
mod localization_wiring;
pub(super) use localization_wiring::{
    localized_panel_button, localized_panel_button_enabled_on_missing,
};
#[cfg(test)]
#[path = "wiring_settings_focus_probe.rs"]
mod wiring_settings_focus_probe;

pub fn app_view(props: AppProps) -> impl IntoElement {
    let font_port = fonts_wiring::system_font_port(&props);
    let locale_port = localization_wiring::system_locale_port(&props);
    let engine_startup = crate::engine_startup::wiring::build(props.engine_startup.clone());
    let warning_texts: Vec<String> = props
        .plan
        .warnings
        .iter()
        .map(StartupWarning::message)
        .collect();
    let pending = signal(PendingOpenState::from_snapshot(props.pending_open));
    let root_session = stored({
        let session = RootSession::with_generation_seed(props.verified_root_generation_seed);
        match &props.trash_provider {
            Some(provider) => session.with_trash_provider(Arc::clone(provider)),
            None => session,
        }
    });
    let ui = DiscoveryUi::new(DiscoveryUiInputs {
        plan: props.plan,
        probe: props.probe,
        fresh_root: props.fresh_root,
        root_inventory: props.root_inventory,
        marker_slot: props.marker_slot,
        verified_root_port: props.verified_root,
        root_session,
        initial_generation: props.initial_generation,
        preview_ticket_seed: props.legacy_preview_ticket_seed,
        migration_intent_ticket_seed: props.migration_intent_ticket_seed,
        verified_root_ticket_seed: props.verified_root_ticket_seed,
    });
    let routes = stored(RouteRegistry::bootstrap());
    let locale = crate::localization::LocaleService::new(locale_port);
    localization_wiring::bind_foreground(locale);
    let appearance_port = props.system_appearance.clone().unwrap_or_else(|| {
        Arc::new(nekooffice_platform::system_appearance::UnavailableSystemAppearancePort)
    });
    let appearance = crate::appearance::AppearanceService::new(appearance_port);
    crate::appearance::bind_foreground(appearance);
    let font_locale = locale
        .snapshot_signal()
        .get_untracked()
        .resolved_tag()
        .as_str()
        .to_owned();
    let font = crate::fonts::FontService::new(font_port, font_locale);
    crate::fonts::bind_foreground(font);
    fonts_wiring::bind_locale(font, locale);
    let commands = stored(CommandRegistry::bootstrap());
    let current_route: Signal<&'static str> = signal(HOME_ROUTE_ID);
    let status: Signal<Option<String>> = signal(None);
    let panel_open: Signal<bool> = signal(false);
    let unsafe_ui = ui.clone();
    let on_unsafe: Rc<dyn Fn()> =
        Rc::new(move || unsafe_ui.invalidate_verified_root_for_settings());
    let stale_ui = ui.clone();
    let on_stale: Rc<dyn Fn()> = Rc::new(move || stale_ui.recheck_verified_root_from_settings());
    let history_access: Arc<dyn crate::startup_migration::root_session::HistoryAccess> =
        match &props.history_access {
            Some(access) => Arc::clone(access),
            None => Arc::new(
                crate::startup_migration::root_session::RootSessionHistoryAccess::new(root_session),
            ),
        };
    let trash_access: Arc<dyn crate::startup_migration::root_session::TrashAccess> =
        Arc::new(crate::startup_migration::root_session::RootSessionTrashAccess::new(root_session));
    let note = crate::note::NoteUi::new(
        props.note_seed,
        props.note_edit_refusal,
        props.note_open_ticket_seed,
        panel_open,
        crate::note::NoteFilePorts::new(
            props.selected_file,
            props.existing_file,
            props.selected_file_read,
        )
        .with_existing_replace_port(props.existing_file_replace)
        .with_tex_project_port(props.tex_project)
        .with_history_access(history_access)
        .with_trash_access(trash_access),
        status,
        current_route,
    )
    .with_locale_snapshot(locale.snapshot_signal())
    .with_engine_startup(engine_startup);
    crate::note::bind_tex_project_guard(note);
    let settings = crate::settings::SettingsUi::new(
        root_session,
        panel_open,
        current_route,
        on_stale,
        on_unsafe,
        Rc::new(move || note.settings_escape_ready()),
        appearance,
        locale,
        font,
    );
    let presentation = ui.verified_root_presentation();
    let recheck_running = ui.verified_root_recheck_running();
    let root_settings = settings;
    effect(move || {
        let running = recheck_running.get();
        let ready = matches!(presentation.get(), VerifiedRootPresentation::Ready { .. });
        if running {
            return;
        }
        root_settings.sync_presentation(ready);
        if let Some(engine) = engine_startup {
            engine.root_ready_changed(ready);
        }
    });
    let window_close_ui = ui.clone();
    app_window()
        .id("main")
        .title("NekoOffice — NKO-100 bootstrap")
        .attributes({
            let mut attributes = WindowAttributes::default();
            attributes.close_on_press = Some(false);
            attributes
        })
        .on_close_press(move |_| {
            window_close_ui.reset_diagnostic_copy();
            window_close_ui.invalidate();
            note.close_requests.update(|count| *count += 1);
        })
        // Disposal belongs to actual window close, not the close button press:
        // a blocked or cancelled close keeps the window and engine UI alive.
        .on_open_change(move |change| {
            if !change.open {
                crate::engine_startup::wiring::dispose(engine_startup);
            }
        })
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window_with_settings(note, &win, settings);
            let trash_save_note = note;
            effect(move || {
                let _ = trash_save_note.trash_after_save.get();
                let _ = trash_save_note.save_phase.get();
                let _ = trash_save_note.save_error.get();
                let _ = trash_save_note.save_status.get();
                let _ = trash_save_note.view.get();
                trash_save_note.poll_trash_after_save();
            });
            let nav_commands = commands.with(|commands| commands.commands().to_vec());
            let nav_ui = ui.clone();
            let location_ui = ui.clone();
            let location_warnings = warning_texts.clone();
            let open_ui = ui.clone();
            let nav_panel_open = panel_open;
            let nav_settings = settings;
            let panel_settings = settings;
            view()
                .test_id("bootstrap-root")
                .flex_1()
                .min_h(px(0.0))
                .flex_col()
                .gap(px(16.0))
                .p(px(24.0))
                .bg(CANVAS)
                .child(
                    text("NekoOffice — NKO-100 bootstrap")
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(TEXT)
                        .test_id("bootstrap-title"),
                )
                .child(
                    text("NKO-100 bootstrap placeholder — the NKO-101 shell is not wired yet.")
                        .text_size(px(13.0))
                        .text_color(MUTED)
                        .test_id("bootstrap-notice"),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .disabled(move || {
                            note.prompt_live() || note.save_pending() || note.trash_panel_busy()
                        })
                        .children(nav_commands.into_iter().map(move |command| {
                            let label = routes.with(|routes| {
                                routes
                                    .resolve(command.route_id)
                                    .map_or("Unknown", |route| route.title)
                            });
                            let suffix = command
                                .route_id
                                .rsplit('.')
                                .next()
                                .unwrap_or(command.route_id);
                            let test_id = format!("command-{suffix}");
                            let command_id = command.id;
                            let command_ui = nav_ui.clone();
                            let is_templates = command.route_id == TEMPLATES_ROUTE_ID;
                            let route_note = note;
                            button()
                                .test_id(&test_id)
                                .when(is_templates, move |button| {
                                    button.element_ref(&route_note.templates_route_ref)
                                })
                                .on_press(move || {
                                    if note.save_pending_untracked() {
                                        return;
                                    }
                                    if note.trash_panel_busy_untracked() {
                                        note.set_trash_busy_status();
                                        return;
                                    }
                                    command_ui.reset_diagnostic_copy();
                                    command_ui.invalidate();
                                    nav_panel_open.set(false);
                                    nav_settings.hide_panel();
                                    let result = commands.with(|commands| {
                                        routes.with(|routes| {
                                            commands
                                                .resolve_route(routes, command_id)
                                                .map(|route| route.id)
                                        })
                                    });
                                    match result {
                                        Ok(HOME_ROUTE_ID) => note.navigate_page(Page::Home),
                                        Ok(TEMPLATES_ROUTE_ID) => {
                                            note.navigate_page(Page::Templates)
                                        }
                                        Ok(other) => status.set(Some(format!(
                                            "Rejected command: Unknown route: {other}"
                                        ))),
                                        Err(error) => {
                                            status.set(Some(format!(
                                                "Rejected command: {}",
                                                describe_dispatch_error(&error)
                                            )));
                                        }
                                    }
                                })
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(BORDER)
                                .bg(move || {
                                    if current_route.get() == command.route_id {
                                        SELECTED
                                    } else {
                                        PANEL
                                    }
                                })
                                .child(text(label).text_size(px(13.0)).text_color(TEXT))
                        })),
                )
                .child(crate::note::tab_strip(note))
                .child(crate::note::trash_dialogs(note))
                .child(when(
                    move || note.history_open.get(),
                    move || crate::note::save_history_panel(note),
                ))
                .child(crate::note::close_prompt_panel(note, win.clone()))
                .child(crate::note::close_feedback(note))
                .child(crate::note::content_area(
                    note,
                    panel_open,
                    routes,
                    move || {
                        if panel_settings.panel_visible.get() {
                            crate::settings::settings_panel(panel_settings, engine_startup)
                                .into_element()
                        } else {
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .flex_col()
                                .disabled(move || note.prompt_live())
                                .child(location_panel(
                                    location_ui.clone(),
                                    location_warnings.clone(),
                                    panel_open,
                                    current_route,
                                    locale,
                                ))
                                .into_element()
                        }
                    },
                ))
                .child(when(
                    move || {
                        note.is_page(Page::Home)
                            && !panel_open.get()
                            && !note.prompt_live()
                            && pending.with(PendingOpenState::has_content)
                    },
                    move || {
                        view()
                            .disabled(move || note.prompt_live())
                            .child(pending_panel(pending, locale))
                    },
                ))
                .child(when(
                    move || note.is_page(Page::Home) && !panel_open.get(),
                    move || {
                        let open = open_ui.clone();
                        let settings_open = panel_settings;
                        // Reverse visual order keeps check-data-locations last in
                        // the DOM/focus order (old Shift+Tab traversal) while
                        // Settings… still renders immediately after it on the row.
                        view()
                            .flex_row_reverse()
                            .gap(px(8.0))
                            .disabled(move || {
                                note.prompt_live() || note.save_pending() || note.trash_panel_busy()
                            })
                            .child(
                                view()
                                    .disabled(move || {
                                        note.open_pending.get()
                                            || note.save_copy_pending()
                                            || note.trash_panel_busy()
                                    })
                                    .child(localization_wiring::localized_button(
                                        locale,
                                        "settings-open",
                                        nekooffice_localization::MessageId::SettingsOpen,
                                        &panel_settings.settings_open_ref,
                                        move || {
                                            if panel_open.get()
                                                || note.prompt_live_untracked()
                                                || note.save_pending_untracked()
                                                || note.open_pending.get_untracked()
                                                || note.save_copy_pending()
                                                || note.trash_panel_busy_untracked()
                                            {
                                                return;
                                            }
                                            settings_open.open_panel();
                                        },
                                    )),
                            )
                            .child(localization_wiring::localized_panel_button(
                                locale,
                                "check-data-locations",
                                nekooffice_localization::MessageId::HomeCheckDataLocations,
                                move || {
                                    if panel_open.get()
                                        || note.prompt_live_untracked()
                                        || note.save_pending_untracked()
                                        || note.trash_panel_busy_untracked()
                                    {
                                        return;
                                    }
                                    note.invalidate_open();
                                    note.invalidate_save_copy();
                                    panel_open.set(true);
                                    current_route.set(HOME_ROUTE_ID);
                                    open.open();
                                },
                            ))
                    },
                ))
                .child(
                    text(move || status.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("bootstrap-status"),
                )
                .child(when(
                    move || note.search_open.get(),
                    move || crate::note::search_overlay(note),
                ))
                .child(when(
                    move || note.palette_open.get(),
                    move || crate::note::command_palette(note),
                ))
        })
}
