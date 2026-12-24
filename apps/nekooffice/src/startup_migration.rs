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
use nsh_core::desktop::WindowAttributes;

mod diagnostic_copy;
mod diagnostic_local_report;
mod diagnostic_local_state;
mod diagnostic_report;
mod discovery;
mod discovery_state;
mod legacy_preview;
mod legacy_preview_panel;
mod legacy_preview_result;
mod location_panel;
mod location_panel_check;
mod location_rows;
mod migration_intent;
mod migration_intent_panel;
mod migration_intent_result;
mod note_file_ports;
mod note_open_bridge;
pub mod pending_open;
mod pending_view;
mod reconciliation;
mod root_creation;
mod root_creation_panel;
mod root_creation_result;
#[path = "root_session.rs"]
pub mod root_session;
pub use root_session::RootSession;
mod verified_root;
mod verified_root_panel;
mod verified_root_ports;
mod verified_root_result;
mod wiring;
mod worker_slot;

use discovery::{DiscoveryUi, DiscoveryUiInputs};
use location_panel::location_panel;
pub(crate) use note_file_ports::{
    unavailable_existing_file_port, unavailable_existing_file_replace_port,
    unavailable_selected_file_port, unavailable_selected_file_read_port,
};
pub(crate) use note_open_bridge::page_panel;
use pending_open::PendingOpenState;
use pending_view::pending_panel;
pub(crate) use verified_root_ports::unavailable_verified_root_port;

type SharedProbe = Arc<dyn RootProbe + Send + Sync>;
type SharedFreshRootPort = Arc<dyn nekooffice_migration::fresh_root::FreshRootPort>;
type SharedRootInventoryPort = Arc<dyn RootInventoryPort>;
type SharedMarkerSlotPort = Arc<dyn MarkerSlotPort>;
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

pub use wiring::app_view;
