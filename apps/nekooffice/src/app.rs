//! NKO-100 product bootstrap root with the NSH 0.10.1 manual component/props
//! seam required to carry the injected read-only startup probe without global
//! state. Startup UI, ticket and discovery details live in `startup_migration`;
//! route page descriptors live here.

use std::sync::Arc;

use nekooffice_migration::fresh_root::FreshRootPort;
use nekooffice_migration::{MarkerSlotPort, RootInventoryPort, RootProbe, StartupPlan};
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::system_appearance::SystemAppearancePort;
use nekooffice_platform::system_locale::SystemLocalePort;
use nekooffice_platform::tex_project::TexProjectPort;
use nekooffice_platform::{
    ExistingFileCheckPort, SelectedFilePort, SelectedFileReadPort, VerifiedRootPort,
};
use nsh_core::{
    element::{
        AnyValue, Children, Component, NoEvent, PropError, PropSpec, Props, Scope, Slot, TsTypes,
    },
    prelude::IntoElement,
};

use crate::note::NoteSeed;
use crate::startup_migration;
use crate::startup_migration::pending_open::PendingOpenSnapshot;
use crate::startup_migration::root_session::{HistoryAccess, TrashProvider};

#[path = "page_view.rs"]
mod page_view;
pub use crate::startup_migration::root_session::{
    RootAuthorization, RootAuthorizationResult, RootSession, RootSessionError,
};
pub(crate) use page_view::{BootstrapPage, describe_dispatch_error, resolved_page};

pub struct App;

#[derive(Clone)]
pub struct AppProps {
    pub(crate) plan: StartupPlan,
    pub(crate) probe: Arc<dyn RootProbe + Send + Sync>,
    pub(crate) fresh_root: Arc<dyn FreshRootPort>,
    pub(crate) root_inventory: Arc<dyn RootInventoryPort>,
    pub(crate) marker_slot: Arc<dyn MarkerSlotPort>,
    pub(crate) selected_file: Arc<dyn SelectedFilePort>,
    pub(crate) existing_file: Arc<dyn ExistingFileCheckPort>,
    pub(crate) existing_file_replace: Arc<dyn ExistingFileReplacePort>,
    pub(crate) selected_file_read: Arc<dyn SelectedFileReadPort>,
    pub(crate) tex_project: Arc<dyn TexProjectPort>,
    pub(crate) verified_root: Arc<dyn VerifiedRootPort>,
    pub(crate) engine_startup: Option<Arc<crate::engine_startup::EngineStartupPlan>>,
    pub(crate) history_access: Option<Arc<dyn HistoryAccess>>,
    pub(crate) trash_provider: Option<Arc<dyn TrashProvider>>,
    pub(crate) system_locale: Option<Arc<dyn SystemLocalePort>>,
    pub(crate) system_appearance: Option<Arc<dyn SystemAppearancePort>>,
    pub(crate) font_catalog: Option<Arc<dyn nekooffice_fonts::FontCatalogPort>>,
    pub(crate) initial_generation: u64,
    pub(crate) pending_open: PendingOpenSnapshot,
    pub(crate) note_seed: NoteSeed,
    pub(crate) note_edit_refusal: bool,
    pub(crate) legacy_preview_ticket_seed: u64,
    pub(crate) migration_intent_ticket_seed: u64,
    pub(crate) note_open_ticket_seed: u64,
    pub(crate) verified_root_ticket_seed: u64,
    pub(crate) verified_root_generation_seed: u64,
}

impl AppProps {
    pub fn new(plan: StartupPlan, probe: Arc<dyn RootProbe + Send + Sync>) -> Self {
        Self::with_initial_generation(plan, probe, 0)
    }

    pub fn with_initial_generation(
        plan: StartupPlan,
        probe: Arc<dyn RootProbe + Send + Sync>,
        initial_generation: u64,
    ) -> Self {
        Self {
            plan,
            probe,
            fresh_root: startup_migration::unavailable_fresh_root_port(),
            root_inventory: startup_migration::unavailable_root_inventory_port(),
            marker_slot: startup_migration::unavailable_marker_slot_port(),
            selected_file: startup_migration::unavailable_selected_file_port(),
            existing_file: startup_migration::unavailable_existing_file_port(),
            existing_file_replace: startup_migration::unavailable_existing_file_replace_port(),
            selected_file_read: startup_migration::unavailable_selected_file_read_port(),
            tex_project: startup_migration::unavailable_tex_project_port(),
            verified_root: startup_migration::unavailable_verified_root_port(),
            engine_startup: None,
            history_access: None,
            trash_provider: None,
            system_locale: None,
            system_appearance: None,
            font_catalog: None,
            initial_generation,
            pending_open: PendingOpenSnapshot::empty(),
            note_seed: NoteSeed::default(),
            note_edit_refusal: false,
            legacy_preview_ticket_seed: 0,
            migration_intent_ticket_seed: 0,
            note_open_ticket_seed: 0,
            verified_root_ticket_seed: 0,
            verified_root_generation_seed: 0,
        }
    }

    pub fn with_pending_open(
        plan: StartupPlan,
        probe: Arc<dyn RootProbe + Send + Sync>,
        pending_open: PendingOpenSnapshot,
    ) -> Self {
        Self {
            plan,
            probe,
            fresh_root: startup_migration::unavailable_fresh_root_port(),
            root_inventory: startup_migration::unavailable_root_inventory_port(),
            marker_slot: startup_migration::unavailable_marker_slot_port(),
            selected_file: startup_migration::unavailable_selected_file_port(),
            existing_file: startup_migration::unavailable_existing_file_port(),
            existing_file_replace: startup_migration::unavailable_existing_file_replace_port(),
            selected_file_read: startup_migration::unavailable_selected_file_read_port(),
            tex_project: startup_migration::unavailable_tex_project_port(),
            verified_root: startup_migration::unavailable_verified_root_port(),
            engine_startup: None,
            history_access: None,
            trash_provider: None,
            system_locale: None,
            system_appearance: None,
            font_catalog: None,
            initial_generation: 0,
            pending_open,
            note_seed: NoteSeed::default(),
            note_edit_refusal: false,
            legacy_preview_ticket_seed: 0,
            migration_intent_ticket_seed: 0,
            note_open_ticket_seed: 0,
            verified_root_ticket_seed: 0,
            verified_root_generation_seed: 0,
        }
    }

    pub fn with_fresh_root_port(mut self, fresh_root: Arc<dyn FreshRootPort>) -> Self {
        self.fresh_root = fresh_root;
        self
    }

    pub fn with_root_inventory_port(mut self, root_inventory: Arc<dyn RootInventoryPort>) -> Self {
        self.root_inventory = root_inventory;
        self
    }

    pub fn with_marker_slot(mut self, marker_slot: Arc<dyn MarkerSlotPort>) -> Self {
        self.marker_slot = marker_slot;
        self
    }

    pub fn with_selected_file_port(mut self, selected_file: Arc<dyn SelectedFilePort>) -> Self {
        self.selected_file = selected_file;
        self
    }

    pub fn with_existing_file_port(
        mut self,
        existing_file: Arc<dyn ExistingFileCheckPort>,
    ) -> Self {
        self.existing_file = existing_file;
        self
    }

    pub fn with_existing_file_replace_port(
        mut self,
        existing_file_replace: Arc<dyn ExistingFileReplacePort>,
    ) -> Self {
        self.existing_file_replace = existing_file_replace;
        self
    }

    pub fn with_selected_file_read_port(
        mut self,
        selected_file_read: Arc<dyn SelectedFileReadPort>,
    ) -> Self {
        self.selected_file_read = selected_file_read;
        self
    }

    pub fn with_tex_project_port(mut self, tex_project: Arc<dyn TexProjectPort>) -> Self {
        self.tex_project = tex_project;
        self
    }

    #[doc(hidden)]
    pub fn with_history_access(mut self, history_access: Arc<dyn HistoryAccess>) -> Self {
        self.history_access = Some(history_access);
        self
    }

    #[doc(hidden)]
    pub fn with_default_history_access(mut self, history_access: Arc<dyn HistoryAccess>) -> Self {
        if self.history_access.is_none() {
            self.history_access = Some(history_access);
        }
        self
    }

    #[doc(hidden)]
    pub fn with_trash_provider(mut self, provider: Arc<dyn TrashProvider>) -> Self {
        self.trash_provider = Some(provider);
        self
    }

    pub fn with_verified_root_port(mut self, verified_root: Arc<dyn VerifiedRootPort>) -> Self {
        self.verified_root = verified_root;
        self
    }

    pub fn with_engine_startup(
        mut self,
        plan: Arc<crate::engine_startup::EngineStartupPlan>,
    ) -> Self {
        self.engine_startup = Some(plan);
        self
    }

    /// Test seam: seed the authorization ticket and RootSession generation
    /// counters to prove exhaustion fail-closed behavior.
    #[doc(hidden)]
    pub fn with_system_locale_port(mut self, port: Arc<dyn SystemLocalePort>) -> Self {
        self.system_locale = Some(port);
        self
    }

    pub fn with_system_appearance_port(mut self, port: Arc<dyn SystemAppearancePort>) -> Self {
        self.system_appearance = Some(port);
        self
    }

    pub fn with_font_catalog(mut self, port: Arc<dyn nekooffice_fonts::FontCatalogPort>) -> Self {
        self.font_catalog = Some(port);
        self
    }
    pub fn with_verified_root_seeds(mut self, ticket: u64, generation: u64) -> Self {
        self.verified_root_ticket_seed = ticket;
        self.verified_root_generation_seed = generation;
        self
    }

    /// Test seam for exhausting the preview ticket counter without waiting
    /// for `u64::MAX` sequential previews.
    #[doc(hidden)]
    pub fn with_legacy_preview_ticket_seed(mut self, seed: u64) -> Self {
        self.legacy_preview_ticket_seed = seed;
        self
    }

    /// Test seam for exhausting the intent ticket counter without waiting for
    /// `u64::MAX` sequential recordings.
    #[doc(hidden)]
    pub fn with_migration_intent_ticket_seed(mut self, seed: u64) -> Self {
        self.migration_intent_ticket_seed = seed;
        self
    }

    /// Seed the app-owned monotonic note document/display sequences so tests
    /// can prove exhaustion fails closed without allocating real tabs.
    pub fn with_note_sequence_seed(mut self, documents: u64, displays: u64) -> Self {
        self.note_seed = NoteSeed {
            documents,
            displays,
        };
        self
    }

    /// Test seam: make the next editor change hit a real docs `StaleInput`
    /// refusal so headless tests can verify control restoration and feedback.
    #[doc(hidden)]
    pub fn with_note_edit_refusal_probe(mut self) -> Self {
        self.note_edit_refusal = true;
        self
    }

    /// Test seam for exhausting the note open picker ticket counter without
    /// waiting for `u64::MAX` sequential picks.
    #[doc(hidden)]
    pub fn with_note_open_ticket_seed(mut self, seed: u64) -> Self {
        self.note_open_ticket_seed = seed;
        self
    }
}

// `#[derive(Props)]` cannot hold `Arc<dyn RootProbe>`: the probe is a shared
// dependency identity, compared by pointer, while the plan, generation and
// initial pending snapshot compare by value as NSH expects for props updates.
impl PartialEq for AppProps {
    fn eq(&self, other: &Self) -> bool {
        self.plan == other.plan
            && self.initial_generation == other.initial_generation
            && self.pending_open == other.pending_open
            && self.note_seed == other.note_seed
            && self.note_edit_refusal == other.note_edit_refusal
            && self.legacy_preview_ticket_seed == other.legacy_preview_ticket_seed
            && self.migration_intent_ticket_seed == other.migration_intent_ticket_seed
            && self.note_open_ticket_seed == other.note_open_ticket_seed
            && self.verified_root_ticket_seed == other.verified_root_ticket_seed
            && self.verified_root_generation_seed == other.verified_root_generation_seed
            && Arc::ptr_eq(&self.probe, &other.probe)
            && Arc::ptr_eq(&self.fresh_root, &other.fresh_root)
            && Arc::ptr_eq(&self.root_inventory, &other.root_inventory)
            && Arc::ptr_eq(&self.marker_slot, &other.marker_slot)
            && Arc::ptr_eq(&self.selected_file, &other.selected_file)
            && Arc::ptr_eq(&self.existing_file, &other.existing_file)
            && Arc::ptr_eq(&self.existing_file_replace, &other.existing_file_replace)
            && Arc::ptr_eq(&self.selected_file_read, &other.selected_file_read)
            && Arc::ptr_eq(&self.tex_project, &other.tex_project)
            && Arc::ptr_eq(&self.verified_root, &other.verified_root)
            && match (&self.engine_startup, &other.engine_startup) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
            && match (&self.history_access, &other.history_access) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
            && match (&self.trash_provider, &other.trash_provider) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
            && match (&self.system_locale, &other.system_locale) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
            && match (&self.system_appearance, &other.system_appearance) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
            && match (&self.font_catalog, &other.font_catalog) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
    }
}

impl Props for AppProps {
    const ITEMS: Option<&'static str> = None;
    const LAZY_CHILDREN: bool = false;
    const GENERIC: bool = false;

    fn spec(_types: &mut TsTypes) -> Vec<PropSpec> {
        Vec::new()
    }

    fn initial() -> Self {
        Self::new(StartupPlan::empty(), startup_migration::unavailable_probe())
    }

    fn set(&mut self, _name: &str, _value: Option<AnyValue>) -> Result<bool, PropError> {
        Ok(false)
    }

    fn set_slot(&mut self, _name: &str, _slot: Option<Slot>) -> bool {
        false
    }

    fn set_children(&mut self, _children: Children) -> bool {
        false
    }
}

impl Component for App {
    type Props = AppProps;
    type Event = NoEvent;

    fn view(props: Self::Props, _cx: Scope<Self::Event>) -> impl IntoElement {
        startup_migration::app_view(props)
    }
}

#[cfg(test)]
mod tests;
