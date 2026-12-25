//! Discovery state construction and inputs extracted from `discovery.rs` to
//! keep the shared check callback module within its line budget.

use std::sync::{Arc, Mutex};

use nekooffice_migration::StartupPlan;
use nekooffice_migration::preflight::{Preflight, PreflightSummary};
use nsh_core::prelude::*;

use super::diagnostic_copy::DiagnosticCopyState;
use super::diagnostic_report::check_report_context;
use super::discovery::DiscoveryUi;
use super::legacy_preview::LegacyPreviewState;
use super::location_panel::{LocationSummary, configuration_row, preflight_rows};
use super::migration_intent::MigrationIntentState;
use super::reconciliation::ReconciliationState;
use super::root_creation::{CheckedAbsentSnapshot, ObservationSnapshot};
use super::root_creation_result::{CreationView, ObservationView};
use super::worker_slot::empty_worker_slot;
use super::{SharedFreshRootPort, SharedMarkerSlotPort, SharedProbe, SharedRootInventoryPort};

pub(super) struct DiscoveryUiInputs {
    pub(super) plan: StartupPlan,
    pub(super) probe: SharedProbe,
    pub(super) fresh_root: SharedFreshRootPort,
    pub(super) root_inventory: SharedRootInventoryPort,
    pub(super) marker_slot: SharedMarkerSlotPort,
    pub(super) initial_generation: u64,
    pub(super) preview_ticket_seed: u64,
    pub(super) migration_intent_ticket_seed: u64,
    pub(super) verified_root_port: super::verified_root_ports::SharedVerifiedRootPort,
    pub(super) root_session: Stored<crate::startup_migration::root_session::RootSession>,
    pub(super) verified_root_ticket_seed: u64,
}

impl DiscoveryUi {
    pub(super) fn new(inputs: DiscoveryUiInputs) -> Self {
        let DiscoveryUiInputs {
            plan,
            probe,
            fresh_root,
            root_inventory,
            marker_slot,
            initial_generation,
            preview_ticket_seed,
            migration_intent_ticket_seed,
            verified_root_port,
            root_session,
            verified_root_ticket_seed,
        } = inputs;
        let (preflight, config_row, initial_rows) = match Preflight::from_plan(&plan) {
            Ok(preflight) => {
                let rows = preflight_rows(&plan, &preflight);
                (Some(preflight), None, rows)
            }
            Err(error) => (None, Some(configuration_row(&plan, &error)), Vec::new()),
        };
        let rows = match &config_row {
            Some(row) => signal(vec![row.clone()]),
            None => signal(initial_rows.clone()),
        };
        let summary = if config_row.is_some() {
            LocationSummary::from_preflight(PreflightSummary::Indeterminate)
        } else {
            LocationSummary::Checking
        };
        let snapshot: Signal<Option<CheckedAbsentSnapshot>> = signal(None);
        let observation_snapshot: Signal<Option<ObservationSnapshot>> = signal(None);
        let reconciliation = ReconciliationState::new(marker_slot.clone());
        let diagnostic_copy =
            DiagnosticCopyState::new(check_report_context(&plan, preflight.as_ref()));
        Self {
            preflight,
            initial_rows,
            config_row,
            probe,
            fresh_root,
            legacy_preview: LegacyPreviewState::new(root_inventory, preview_ticket_seed),
            migration_intent: MigrationIntentState::new(marker_slot, migration_intent_ticket_seed),
            reconciliation,
            verified_root: super::verified_root::VerifiedRootState::new(
                verified_root_port,
                root_session,
                verified_root_ticket_seed,
            ),
            diagnostic_copy,
            rows,
            summary: signal(summary),
            generation: signal(initial_generation),
            epoch: signal(initial_generation),
            epoch_overflow: signal(false),
            active_ticket: signal(None),
            retry_active: signal(false),
            snapshot,
            observation_snapshot,
            creation_view: signal(CreationView::Idle),
            observation_view: signal(ObservationView::Idle),
            creation_ticket: signal(None),
            observation_ticket: signal(None),
            creation_counter: signal(0),
            creation_cancel_requested: signal(false),
            creation_cancel: Arc::new(Mutex::new(None)),
            worker_occupied: empty_worker_slot(),
            task_owner: Owner::current(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup_migration::legacy_preview::build_legacy_inventory_snapshot;
    use crate::startup_migration::legacy_preview_result::LegacyPreviewView;
    use crate::startup_migration::migration_intent_result::MigrationIntentView;
    use crate::startup_migration::reconciliation::ReconciliationView;
    use crate::startup_migration::reconciliation::build_reconciliation_snapshot;
    use crate::startup_migration::root_creation::{
        build_checked_snapshot, build_observation_snapshot,
    };
    use crate::startup_migration::root_session::RootSession;
    use crate::startup_migration::verified_root::VerifiedRootSnapshot;
    use crate::startup_migration::verified_root_result::{
        BUSY, STALE, VerifiedRootConfirmView, VerifiedRootView,
    };
    use crate::startup_migration::{
        unavailable_fresh_root_port, unavailable_marker_slot_port, unavailable_root_inventory_port,
        unavailable_verified_root_port,
    };
    use nekooffice_migration::verified_root::RootUseMode;
    use nekooffice_migration::{
        CandidateOutcome, CandidateStatus, RootPresence, RootProbe, RootProbeError,
        StartupEnvironment, plan_from_environment,
    };
    use nsh_core::element::Root;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingProbe(Arc<AtomicUsize>);

    impl RootProbe for CountingProbe {
        fn probe(
            &self,
            _root: &nekooffice_migration::CandidateRoot,
        ) -> Result<RootPresence, RootProbeError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(RootPresence::Absent)
        }
    }

    fn outcomes(statuses: [CandidateStatus; 3]) -> Vec<CandidateOutcome> {
        ["nekooffice", "dev.nekowite.app", "nekooffice.migration"]
            .into_iter()
            .zip(statuses)
            .map(|(id, status)| CandidateOutcome { id, status })
            .collect()
    }

    fn make_ui() -> (DiscoveryUi, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some(std::ffi::OsString::from("/tmp/nko-internal-xdg")),
            home: None,
        });
        assert!(plan.configuration_failure.is_none());
        let probe: SharedProbe = Arc::new(CountingProbe(Arc::clone(&calls)));
        let ui = DiscoveryUi::new(DiscoveryUiInputs {
            plan,
            probe,
            fresh_root: unavailable_fresh_root_port(),
            root_inventory: unavailable_root_inventory_port(),
            marker_slot: unavailable_marker_slot_port(),
            initial_generation: 1,
            preview_ticket_seed: 0,
            migration_intent_ticket_seed: 0,
            verified_root_port: unavailable_verified_root_port(),
            root_session: stored(RootSession::new()),
            verified_root_ticket_seed: 0,
        });
        (ui, calls)
    }

    #[component]
    fn InternalProbe() -> impl IntoElement {
        let mut report = String::new();
        let (ui, _) = make_ui();
        let preflight = ui.preflight.clone().expect("preflight");
        let all = outcomes([
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ]);
        ui.generation.set(1);
        ui.epoch.set(1);
        ui.verified_root.snapshot.set(Some(VerifiedRootSnapshot {
            preflight: preflight.clone(),
            outcomes: all.clone(),
            generation: 1,
            epoch: 1,
            mode: RootUseMode::CreateFresh,
            rows: Vec::new(),
            target: "/tmp/nko-internal-xdg/nekooffice".to_owned(),
        }));
        ui.verified_root
            .view
            .set(VerifiedRootView::Confirm(VerifiedRootConfirmView {
                mode: RootUseMode::CreateFresh,
                rows: Vec::new(),
                target: "/tmp/nko-internal-xdg/nekooffice".to_owned(),
            }));
        ui.worker_occupied.store(true, Ordering::Release);
        ui.confirm_verified_root_authorization();
        let busy = match ui.verified_root.view.get_untracked() {
            VerifiedRootView::Outcome(outcome) => {
                format!("{}:{}", outcome.kind.label(), outcome.message == BUSY)
            }
            _ => "not-outcome".to_owned(),
        };
        report.push_str(&format!("busy={busy}|"));
        ui.worker_occupied.store(false, Ordering::Release);

        let (stale_ui, _) = make_ui();
        stale_ui.generation.set(2);
        stale_ui.epoch.set(1);
        stale_ui
            .verified_root
            .snapshot
            .set(Some(VerifiedRootSnapshot {
                preflight: preflight.clone(),
                outcomes: all.clone(),
                generation: 1,
                epoch: 1,
                mode: RootUseMode::CreateFresh,
                rows: Vec::new(),
                target: "/tmp/nko-internal-xdg/nekooffice".to_owned(),
            }));
        stale_ui
            .verified_root
            .view
            .set(VerifiedRootView::Confirm(VerifiedRootConfirmView {
                mode: RootUseMode::CreateFresh,
                rows: Vec::new(),
                target: "/tmp/nko-internal-xdg/nekooffice".to_owned(),
            }));
        stale_ui.confirm_verified_root_authorization();
        let stale = match stale_ui.verified_root.view.get_untracked() {
            VerifiedRootView::Outcome(outcome) => format!(
                "{}:{}:{}",
                outcome.kind.label(),
                outcome.message == STALE,
                stale_ui.verified_root.snapshot.get_untracked().is_none()
            ),
            _ => "not-outcome".to_owned(),
        };
        report.push_str(&format!("stale={stale}|"));

        let (guards, probe_calls) = make_ui();
        let preflight = guards.preflight.clone().expect("preflight");
        guards.generation.set(1);
        guards.epoch.set(1);
        guards
            .snapshot
            .set(build_checked_snapshot(&preflight, &all, 1, 1, Vec::new()));
        let new_only = outcomes([
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ]);
        guards
            .observation_snapshot
            .set(build_observation_snapshot(&preflight, &new_only, 1, 1));
        let legacy = outcomes([
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ]);
        guards
            .legacy_preview
            .snapshot
            .set(build_legacy_inventory_snapshot(&preflight, &legacy, 1, 1));
        let marker = outcomes([
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
        ]);
        guards
            .reconciliation
            .snapshot
            .set(build_reconciliation_snapshot(&preflight, &marker, 1, 1));
        guards.verified_root.view.set(VerifiedRootView::Running);
        guards.begin_confirmation();
        guards.begin_observation();
        guards.begin_legacy_preview();
        guards.begin_migration_intent_confirmation();
        guards.begin_reconciliation_review();
        guards.open();
        guards.retry();
        let old_views_idle = matches!(guards.creation_view.get_untracked(), CreationView::Idle)
            && matches!(
                guards.observation_view.get_untracked(),
                ObservationView::Idle
            )
            && matches!(
                guards.legacy_preview.view.get_untracked(),
                LegacyPreviewView::Idle
            )
            && matches!(
                guards.migration_intent.view.get_untracked(),
                MigrationIntentView::Idle
            )
            && matches!(
                guards.reconciliation.view.get_untracked(),
                ReconciliationView::Idle
            );
        let still_running = matches!(
            guards.verified_root.view.get_untracked(),
            VerifiedRootView::Running
        );
        report.push_str(&format!(
            "guards={}:{}:{}:{}",
            old_views_idle,
            guards.active_ticket.get_untracked().is_none(),
            probe_calls.load(Ordering::SeqCst) == 0,
            still_running
        ));
        nsh_core::element::desktop::window()
            .id("internal-probe")
            .title("Internal probe")
            .content(move || text(report.clone()).test_id("internal-report"))
    }

    #[test]
    fn busy_stale_outcomes_and_direct_old_handlers_are_guarded() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<InternalProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:internal-report")?;
        let report = app
            .screen()
            .accessibility(Some("id:internal-report"))?
            .expect("report")
            .name;
        assert_eq!(
            report,
            "busy=busy:true|stale=stale:true:true|guards=true:true:true:true"
        );
        Ok(())
    }
}
