//! Startup data-location read-only diagnostic UI, ticket lifecycle and single
//! NSH root builder. All filesystem work is delegated to the injected probe.

use nekooffice_migration::{
    CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupWarning,
};
use nsh_base::button;
use nsh_core::{
    element::{AdaptiveColor, Root, desktop::window as app_window},
    prelude::*,
};
use std::sync::Arc;

use crate::app::{App, AppProps, BootstrapPage, describe_dispatch_error, resolved_page};
use crate::command::CommandRegistry;
use crate::route::{HOME_ROUTE_ID, RouteRegistry};

mod discovery;
mod location_panel;
mod location_rows;
pub mod pending_open;
mod pending_view;
mod root_creation;
mod root_creation_panel;
mod root_creation_result;
mod worker_slot;

use discovery::DiscoveryUi;
use location_panel::location_panel;
use pending_open::PendingOpenState;
use pending_view::pending_panel;

type SharedProbe = Arc<dyn RootProbe + Send + Sync>;
type SharedFreshRootPort = Arc<dyn nekooffice_migration::fresh_root::FreshRootPort>;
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

/// The single production/test NSH root constructor for `App`.
pub fn app_root(props: AppProps) -> Root {
    Root::new::<App>(move || props.clone())
}

const CANVAS: AdaptiveColor = AdaptiveColor::rgb(0xfbfaf6, 0x171714);
const PANEL: AdaptiveColor = AdaptiveColor::rgb(0xfffefb, 0x24241f);
const SELECTED: AdaptiveColor = AdaptiveColor::rgb(0xe7e5df, 0x393832);
const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xe7e3db, 0x37362f);
const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x292a27, 0xf0eee8);
const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x706d68, 0xa5a198);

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
    let ui = DiscoveryUi::new(
        props.plan,
        props.probe,
        props.fresh_root,
        props.initial_generation,
    );
    let routes = stored(RouteRegistry::bootstrap());
    let commands = stored(CommandRegistry::bootstrap());
    let current_route: Signal<&'static str> = signal(HOME_ROUTE_ID);
    let status: Signal<Option<String>> = signal(None);
    let panel_open: Signal<bool> = signal(false);
    app_window()
        .id("main")
        .title("NekoOffice — NKO-100 bootstrap")
        .content(move || {
            let nav_commands = commands.with(|commands| commands.commands().to_vec());
            let nav_ui = ui.clone();
            let panel_ui = ui.clone();
            let open_ui = ui.clone();
            let panel_warnings = warning_texts.clone();
            let nav_panel_open = panel_open;
            view()
                .test_id("bootstrap-root")
                .flex_1()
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
                                        Ok(next_route) => {
                                            current_route.set(next_route);
                                            status.set(None);
                                        }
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
                .child(
                    when(
                        move || panel_open.get(),
                        move || {
                            location_panel(
                                panel_ui.clone(),
                                panel_warnings.clone(),
                                panel_open,
                                current_route,
                            )
                        },
                    )
                    .otherwise(move || {
                        each(
                            move || {
                                let route_id = current_route.get();
                                vec![routes.with(|routes| resolved_page(routes, route_id))]
                            },
                            |page: &BootstrapPage| page.key.clone(),
                            |page, _| page_panel(page),
                        )
                    }),
                )
                .child(when(
                    move || {
                        current_route.get() == HOME_ROUTE_ID
                            && !panel_open.get()
                            && pending.with(PendingOpenState::has_content)
                    },
                    move || pending_panel(pending),
                ))
                .child(when(
                    move || current_route.get() == HOME_ROUTE_ID && !panel_open.get(),
                    move || {
                        let open = open_ui.clone();
                        panel_button("check-data-locations", "Check data locations", move || {
                            if panel_open.get() {
                                return;
                            }
                            panel_open.set(true);
                            current_route.set(HOME_ROUTE_ID);
                            open.open();
                        })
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

pub(crate) fn page_panel(page: ReadSignal<BootstrapPage>) -> impl IntoElement {
    let test_id = page.get_untracked().test_id;
    let body = when(
        move || page.get().error.is_some(),
        move || {
            view().child(
                text(move || page.get().error.clone().unwrap_or_default())
                    .text_size(px(13.0))
                    .text_color(TEXT)
                    .test_id("page-error-message"),
            )
        },
    )
    .otherwise(move || {
        view().child(
            text(move || page.get().body.clone())
                .text_size(px(13.0))
                .text_color(MUTED)
                .test_id("page-body"),
        )
    });
    view()
        .test_id(&test_id)
        .flex_col()
        .gap(px(8.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || page.get().title.clone())
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("page-title"),
        )
        .child(body)
}
