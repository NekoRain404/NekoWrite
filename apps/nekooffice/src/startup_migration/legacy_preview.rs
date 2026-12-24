//! Read-only legacy-root inventory preview lifecycle: the checked-legacy
//! snapshot, its guarded single-worker preview flow and Retry without
//! invalidating the check snapshot. All IO stays behind the injected port.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, LegacyInventoryBinding, LegacyInventorySummary, RootInventoryPort,
    escape_inventory_display,
};
use nsh_core::{
    element::{blocking, spawn},
    prelude::*,
};

use super::SharedRootInventoryPort;
use super::discovery::DiscoveryUi;
use super::legacy_preview_result::{LegacyPreviewOutcomeView, LegacyPreviewView};
use super::root_creation_result::{CreationView, ObservationView};
use super::worker_slot::WorkerLease;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyInventorySnapshot {
    pub(super) preflight: Preflight,
    pub(super) outcomes: Vec<CandidateOutcome>,
    pub(super) generation: u64,
    pub(super) epoch: u64,
}

/// Only a complete unique legacy-only Preflight result (new absent, legacy
/// present-unverified, marker absent in fixed order) with non-zero generation
/// and epoch may become a preview snapshot.
pub(super) fn build_legacy_inventory_snapshot(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
) -> Option<LegacyInventorySnapshot> {
    if generation == 0 || epoch == 0 {
        return None;
    }
    LegacyInventoryBinding::from_checked_legacy(preflight, outcomes, generation, epoch).ok()?;
    Some(LegacyInventorySnapshot {
        preflight: preflight.clone(),
        outcomes: outcomes.to_vec(),
        generation,
        epoch,
    })
}

#[derive(Clone)]
pub(super) struct LegacyPreviewState {
    pub(super) snapshot: Signal<Option<LegacyInventorySnapshot>>,
    pub(super) view: Signal<LegacyPreviewView>,
    pub(super) ticket: Signal<Option<u64>>,
    pub(super) counter: Signal<u64>,
    pub(super) root_inventory: SharedRootInventoryPort,
}

impl LegacyPreviewState {
    pub(super) fn new(root_inventory: SharedRootInventoryPort, ticket_seed: u64) -> Self {
        Self {
            snapshot: signal(None),
            view: signal(LegacyPreviewView::Idle),
            ticket: signal(None),
            counter: signal(ticket_seed),
            root_inventory,
        }
    }

    /// Invalidation clears the snapshot and preview ticket/view before the
    /// epoch advances, so every late worker result fails its guard.
    pub(super) fn reset(&self) {
        self.snapshot.set(None);
        self.ticket.set(None);
        self.view.set(LegacyPreviewView::Idle);
    }

    pub(super) fn record_check_result(
        &self,
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) {
        self.snapshot.set(build_legacy_inventory_snapshot(
            preflight, outcomes, generation, epoch,
        ));
    }
}

fn legacy_root_fallback(preflight: &Preflight) -> String {
    preflight
        .targets()
        .get(1)
        .map(|target| escape_inventory_display(target.root.as_os_str()))
        .unwrap_or_default()
}

impl DiscoveryUi {
    pub(super) fn legacy_preview_view(&self) -> Signal<LegacyPreviewView> {
        self.legacy_preview.view
    }

    fn worker_available(&self) -> bool {
        !self.worker_occupied.load(Ordering::Acquire)
    }

    fn legacy_snapshot_is_current(&self, snapshot: &LegacyInventorySnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.generation != 0
            && snapshot.epoch != 0
            && snapshot.generation == self.generation.get()
            && snapshot.epoch == self.epoch.get()
            && self.active_ticket.get().is_none()
    }

    pub(super) fn can_offer_legacy_preview(&self) -> bool {
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            return false;
        };
        matches!(self.legacy_preview.view.get(), LegacyPreviewView::Idle)
            && matches!(self.creation_view.get(), CreationView::Idle)
            && matches!(self.observation_view.get(), ObservationView::Idle)
            && self.legacy_snapshot_is_current(&snapshot)
            && self.worker_available()
    }

    pub(super) fn legacy_preview_retry_available(&self) -> bool {
        let LegacyPreviewView::Outcome(outcome) = self.legacy_preview.view.get() else {
            return false;
        };
        if !outcome.can_retry {
            return false;
        }
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            return false;
        };
        self.legacy_snapshot_is_current(&snapshot) && self.worker_available()
    }

    fn show_legacy_preview_outcome(&self, outcome: LegacyPreviewOutcomeView) {
        self.legacy_preview.ticket.set(None);
        self.legacy_preview
            .view
            .set(LegacyPreviewView::Outcome(outcome));
    }

    pub(super) fn begin_legacy_preview(&self) {
        if !self.can_offer_legacy_preview() || !self.new_view_idle() {
            return;
        }
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            return;
        };
        let binding_result = LegacyInventoryBinding::from_checked_legacy(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        );
        let root_display = match &binding_result {
            Ok(binding) => binding.root_escaped_display(),
            Err(_) => legacy_root_fallback(&snapshot.preflight),
        };
        if !self.legacy_snapshot_is_current(&snapshot) {
            self.legacy_preview.snapshot.set(None);
            self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::stale(root_display));
            return;
        }
        let binding = match binding_result {
            Ok(binding) => binding,
            Err(_) => {
                let retry = self.legacy_snapshot_is_current(&snapshot) && self.worker_available();
                self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::malformed(
                    root_display,
                    retry,
                ));
                return;
            }
        };
        self.launch_legacy_preview(&snapshot, binding, root_display);
    }

    pub(super) fn retry_legacy_preview(&self) {
        let LegacyPreviewView::Outcome(outcome) = self.legacy_preview.view.get() else {
            return;
        };
        if !outcome.can_retry {
            return;
        }
        let root_display = outcome.root_display.clone();
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::stale(root_display));
            return;
        };
        if self.epoch_overflow.get() || !self.legacy_snapshot_is_current(&snapshot) {
            self.legacy_preview.snapshot.set(None);
            self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::stale(root_display));
            return;
        }
        let binding = match LegacyInventoryBinding::from_checked_legacy(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        ) {
            Ok(binding) => binding,
            Err(_) => {
                let retry = self.worker_available();
                self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::malformed(
                    root_display,
                    retry,
                ));
                return;
            }
        };
        // Retry keeps the checked legacy-only snapshot and binding: it only
        // allocates a new preview ticket, so the old ticket's late result is
        // dropped while the check result stays unchanged.
        self.launch_legacy_preview(&snapshot, binding, root_display);
    }

    fn launch_legacy_preview(
        &self,
        snapshot: &LegacyInventorySnapshot,
        binding: LegacyInventoryBinding,
        root_display: String,
    ) {
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::busy(root_display));
            return;
        };
        let Some(ticket) = self.legacy_preview.counter.get().checked_add(1) else {
            drop(lease);
            self.show_legacy_preview_outcome(LegacyPreviewOutcomeView::ticket_exhausted(
                root_display,
            ));
            return;
        };
        self.legacy_preview.counter.set(ticket);
        self.legacy_preview.ticket.set(Some(ticket));
        self.legacy_preview
            .view
            .set(LegacyPreviewView::running(root_display.clone()));
        self.spawn_legacy_preview_worker(snapshot.clone(), binding, root_display, ticket, lease);
    }

    fn spawn_legacy_preview_worker(
        &self,
        snapshot: LegacyInventorySnapshot,
        binding: LegacyInventoryBinding,
        root_display: String,
        ticket: u64,
        lease: WorkerLease,
    ) {
        let request = binding.request().clone();
        let port: Arc<dyn RootInventoryPort> = Arc::clone(&self.legacy_preview.root_inventory);
        // Worker boundary: only the request, port, preview ticket and shared
        // worker lease cross into the blocking closure.
        let worker = blocking(move || {
            let _lease = lease;
            let result = port.list_top_level(&request);
            (ticket, result)
        });
        let preview_state = self.legacy_preview.clone();
        let active_ticket = self.active_ticket;
        let epoch = self.epoch;
        let generation = self.generation;
        let epoch_overflow = self.epoch_overflow;
        let worker_occupied = Arc::clone(&self.worker_occupied);
        // Results return to the engine thread and must be owned by the App
        // component, not the transient panel branch that spawned them.
        self.task_owner.run(|| {
            spawn(async move {
                let (outcome_ticket, result) = match worker.await {
                    Ok((worker_ticket, result)) => (worker_ticket, Ok(result)),
                    Err(_) => (ticket, Err(())),
                };
                if preview_state.ticket.get() != Some(outcome_ticket)
                    || epoch.get() != snapshot.epoch
                    || generation.get() != snapshot.generation
                    || epoch_overflow.get()
                    || preview_state.snapshot.get().as_ref() != Some(&snapshot)
                    || active_ticket.get().is_some()
                    || !matches!(preview_state.view.get(), LegacyPreviewView::Running { .. })
                {
                    return;
                }
                let retry_available = !worker_occupied.load(Ordering::Acquire);
                let outcome = match result {
                    Ok(Ok(listing)) => match LegacyInventorySummary::from_listing(&listing) {
                        Ok(summary) => LegacyPreviewOutcomeView::summary(
                            root_display,
                            summary,
                            retry_available,
                        ),
                        Err(_) => {
                            LegacyPreviewOutcomeView::malformed(root_display, retry_available)
                        }
                    },
                    Ok(Err(failure)) => {
                        LegacyPreviewOutcomeView::failure(root_display, failure, retry_available)
                    }
                    Err(()) => {
                        LegacyPreviewOutcomeView::worker_stopped(root_display, retry_available)
                    }
                };
                preview_state.ticket.set(None);
                preview_state.view.set(LegacyPreviewView::Outcome(outcome));
            });
        });
    }
}
