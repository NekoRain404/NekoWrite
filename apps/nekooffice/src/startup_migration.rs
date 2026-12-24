//! Startup data-location read-only diagnostic UI, ticket lifecycle and single
//! NSH root builder. All filesystem work is delegated to the injected probe.

use nekooffice_migration::{
    CandidateRoot, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest, RootInventoryFailure,
    RootInventoryListing, RootInventoryPort, RootInventoryRequest, RootPresence, RootProbe,
    RootProbeError, StartupWarning,
};
use nsh_base::button;
use nsh_core::{
    element::{AdaptiveColor, Root, desktop::window as app_window},
    prelude::*,
};
use std::sync::Arc;

use crate::app::{App, AppProps, describe_dispatch_error};
use crate::command::CommandRegistry;
use crate::route::{HOME_ROUTE_ID, RouteRegistry, TEMPLATES_ROUTE_ID};
use nekooffice_docs::Page;
use nekooffice_platform::{
    CancelFlag, SelectedFilePort, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nsh_core::desktop::WindowAttributes;

mod diagnostic_copy;
mod diagnostic_local_report;
mod diagnostic_local_state;
mod diagnostic_report;
mod discovery;
mod legacy_preview;
mod legacy_preview_panel;
mod legacy_preview_result;
mod location_panel;
mod location_panel_check;
mod location_rows;
mod migration_intent;
mod migration_intent_panel;
mod migration_intent_result;
mod note_open_bridge;
pub mod pending_open;
mod pending_view;
mod reconciliation;
mod root_creation;
mod root_creation_panel;
mod root_creation_result;
mod worker_slot;

use discovery::{DiscoveryUi, DiscoveryUiInputs};
use location_panel::location_panel;
pub(crate) use note_open_bridge::page_panel;
use pending_open::PendingOpenState;
use pending_view::pending_panel;

type SharedProbe = Arc<dyn RootProbe + Send + Sync>;
type SharedFreshRootPort = Arc<dyn nekooffice_migration::fresh_root::FreshRootPort>;
type SharedRootInventoryPort = Arc<dyn RootInventoryPort>;
type SharedMarkerSlotPort = Arc<dyn MarkerSlotPort>;
type SharedSelectedFilePort = Arc<dyn SelectedFilePort>;
#[derive(Clone, Copy, Debug)]
struct UnavailableProbe;

impl RootProbe for UnavailableProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Err(RootProbeError::new("startup root probe was not injected"))
    }
}

pub(crate) fn unavailable_probe() -> SharedProbe {
    Arc::new(UnavailableProbe)
}

struct UnavailableFreshRootPort;

impl nekooffice_migration::fresh_root::FreshRootPort for UnavailableFreshRootPort {
    fn create(
        &self,
        _request: &nekooffice_migration::fresh_root::FreshRootRequest,
        _cancel: &nekooffice_migration::fresh_root::CancelFlag,
    ) -> nekooffice_migration::fresh_root::FreshRootCreateOutcome {
        nekooffice_migration::fresh_root::FreshRootCreateOutcome::RefusedNoChange(
            nekooffice_migration::fresh_root::FreshRootRefusal::Unsupported,
        )
    }

    fn observe(
        &self,
        _request: &nekooffice_migration::fresh_root::FreshRootRequest,
    ) -> nekooffice_migration::fresh_root::FreshRootObserveOutcome {
        nekooffice_migration::fresh_root::FreshRootObserveOutcome::Indeterminate
    }
}

pub(crate) fn unavailable_fresh_root_port() -> SharedFreshRootPort {
    // The default port shares one pointer so two default AppProps still
    // compare equal by dependency identity.
    static DEFAULT: std::sync::OnceLock<SharedFreshRootPort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableFreshRootPort)))
}

struct UnavailableRootInventoryPort;

impl RootInventoryPort for UnavailableRootInventoryPort {
    // Fail closed: the default port never fabricates an empty listing.
    fn list_top_level(
        &self,
        _request: &RootInventoryRequest,
    ) -> Result<RootInventoryListing, RootInventoryFailure> {
        Err(RootInventoryFailure::Unavailable)
    }
}

pub(crate) fn unavailable_root_inventory_port() -> SharedRootInventoryPort {
    static DEFAULT: std::sync::OnceLock<SharedRootInventoryPort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableRootInventoryPort)))
}

struct UnavailableMarkerSlotPort;

impl MarkerSlotPort for UnavailableMarkerSlotPort {
    fn bind_commit_port(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<Box<dyn nekooffice_migration::persisted_intent::CommitPort + Send>, MarkerSlotFailure>
    {
        Err(MarkerSlotFailure::Unavailable)
    }

    fn inspect(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<nekooffice_migration::migration_intent::MarkerInspectOutcome, MarkerSlotFailure>
    {
        Err(MarkerSlotFailure::Unavailable)
    }
}

pub(crate) fn unavailable_marker_slot_port() -> SharedMarkerSlotPort {
    // The default port shares one pointer so two default AppProps still
    // compare equal by dependency identity, and every call fails closed.
    static DEFAULT: std::sync::OnceLock<SharedMarkerSlotPort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableMarkerSlotPort)))
}

struct UnavailableSelectedFilePort;

impl SelectedFilePort for UnavailableSelectedFilePort {
    fn write_new_file(
        &self,
        _request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        SelectedFileWriteOutcome::Unavailable
    }
}

pub(crate) fn unavailable_selected_file_port() -> SharedSelectedFilePort {
    static DEFAULT: std::sync::OnceLock<SharedSelectedFilePort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableSelectedFilePort)))
}

/// The single production/test NSH root constructor for `App`.
pub fn app_root(props: AppProps) -> Root {
    Root::new::<App>(move || props.clone())
}

pub(crate) const CANVAS: AdaptiveColor = AdaptiveColor::rgb(0xfbfaf6, 0x171714);
pub(crate) const PANEL: AdaptiveColor = AdaptiveColor::rgb(0xfffefb, 0x24241f);
pub(crate) const SELECTED: AdaptiveColor = AdaptiveColor::rgb(0xe7e5df, 0x393832);
pub(crate) const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xe7e3db, 0x37362f);
pub(crate) const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x292a27, 0xf0eee8);
pub(crate) const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x706d68, 0xa5a198);

fn panel_button(
    test_id: &str,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(text(label).text_size(px(13.0)).text_color(TEXT))
}

pub fn app_view(props: AppProps) -> impl IntoElement {
    let warning_texts: Vec<String> = props
        .plan
        .warnings
        .iter()
        .map(StartupWarning::message)
        .collect();
    let pending = signal(PendingOpenState::from_snapshot(props.pending_open));
    let ui = DiscoveryUi::new(DiscoveryUiInputs {
        plan: props.plan,
        probe: props.probe,
        fresh_root: props.fresh_root,
        root_inventory: props.root_inventory,
        marker_slot: props.marker_slot,
        initial_generation: props.initial_generation,
        preview_ticket_seed: props.legacy_preview_ticket_seed,
        migration_intent_ticket_seed: props.migration_intent_ticket_seed,
    });
    let routes = stored(RouteRegistry::bootstrap());
    let commands = stored(CommandRegistry::bootstrap());
    let current_route: Signal<&'static str> = signal(HOME_ROUTE_ID);
    let status: Signal<Option<String>> = signal(None);
    let panel_open: Signal<bool> = signal(false);
    let note = crate::note::NoteUi::new(
        props.note_seed,
        props.note_edit_refusal,
        props.note_open_ticket_seed,
        panel_open,
        props.selected_file,
        status,
        current_route,
    );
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
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            let nav_commands = commands.with(|commands| commands.commands().to_vec());
            let nav_ui = ui.clone();
            let location_ui = ui.clone();
            let location_warnings = warning_texts.clone();
            let open_ui = ui.clone();
            let nav_panel_open = panel_open;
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
                        .disabled(move || note.prompt_live() || note.save_pending())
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
                            button()
                                .test_id(&test_id)
                                .on_press(move || {
                                    if note.save_pending_untracked() {
                                        return;
                                    }
                                    command_ui.reset_diagnostic_copy();
                                    command_ui.invalidate();
                                    nav_panel_open.set(false);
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
                .child(crate::note::close_prompt_panel(note, win.clone()))
                .child(crate::note::close_feedback(note))
                .child(crate::note::content_area(
                    note,
                    panel_open,
                    routes,
                    move || {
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
                            ))
                            .into_element()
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
                            .child(pending_panel(pending))
                    },
                ))
                .child(when(
                    move || note.is_page(Page::Home) && !panel_open.get(),
                    move || {
                        let open = open_ui.clone();
                        view()
                            .disabled(move || note.prompt_live() || note.save_pending())
                            .child(panel_button(
                                "check-data-locations",
                                "Check data locations",
                                move || {
                                    if panel_open.get()
                                        || note.prompt_live_untracked()
                                        || note.save_pending_untracked()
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
        })
}
