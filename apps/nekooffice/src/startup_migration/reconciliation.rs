//! Read-only pending migration intent review lifecycle: guarded snapshot,
//! single-worker marker inspection and finite outcome presentation. All OS
//! effects stay behind the injected marker slot port; nothing is written,
//! deleted, migrated or authorized.

use std::sync::atomic::Ordering;

use nekooffice_migration::CandidateOutcome;
use nekooffice_migration::escape_inventory_display;
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::reconciliation::{
    MigrationReviewOutcome, PendingMigrationBinding, inspect_pending_migration,
};
use nsh_core::{
    element::{blocking, spawn},
    prelude::*,
};

use super::SharedMarkerSlotPort;
use super::discovery::DiscoveryUi;
use super::legacy_preview_result::LegacyPreviewView;
use super::migration_intent_result::MigrationIntentView;
use super::root_creation_result::{CreationView, ObservationView};
use super::worker_slot::WorkerLease;

mod panel;
mod result;

pub(super) use panel::reconciliation_surface;
pub(super) use result::{
    ACTION_TEXT, ReconciliationOutcome, ReconciliationPaths, ReconciliationView,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReconciliationSnapshot {
    pub(super) preflight: Preflight,
    pub(super) outcomes: Vec<CandidateOutcome>,
    pub(super) generation: u64,
    pub(super) epoch: u64,
}

/// Only a complete unique marker-present check (marker present, each root
/// absent or present-unverified, fixed role order, nonzero stamps) becomes a
/// review snapshot; anything else clears it.
pub(super) fn build_reconciliation_snapshot(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
) -> Option<ReconciliationSnapshot> {
    if generation == 0 || epoch == 0 {
        return None;
    }
    PendingMigrationBinding::from_checked_pending(preflight, outcomes, generation, epoch).ok()?;
    Some(ReconciliationSnapshot {
        preflight: preflight.clone(),
        outcomes: outcomes.to_vec(),
        generation,
        epoch,
    })
}

fn paths_from_binding(binding: &PendingMigrationBinding) -> ReconciliationPaths {
    ReconciliationPaths {
        source_display: escape_inventory_display(binding.source_raw()),
        target_display: escape_inventory_display(binding.target_raw()),
        marker_display: escape_inventory_display(binding.marker_raw()),
    }
}

fn fallback_paths(preflight: &Preflight) -> ReconciliationPaths {
    let targets = preflight.targets();
    let display = |index: usize| {
        targets
            .get(index)
            .map(|target| escape_inventory_display(target.root.as_os_str()))
            .unwrap_or_default()
    };
    ReconciliationPaths {
        source_display: display(1),
        target_display: display(0),
        marker_display: display(2),
    }
}

#[derive(Clone)]
pub(super) struct ReconciliationState {
    pub(super) snapshot: Signal<Option<ReconciliationSnapshot>>,
    pub(super) view: Signal<ReconciliationView>,
    pub(super) ticket: Signal<Option<u64>>,
    pub(super) marker_slot: SharedMarkerSlotPort,
}

impl ReconciliationState {
    pub(super) fn new(marker_slot: SharedMarkerSlotPort) -> Self {
        Self {
            snapshot: signal(None),
            view: signal(ReconciliationView::Idle),
            ticket: signal(None),
            marker_slot,
        }
    }

    /// Invalidation clears the snapshot, review ticket and view before the
    /// epoch advances, so every late worker result fails its guard.
    pub(super) fn reset(&self) {
        self.snapshot.set(None);
        self.ticket.set(None);
        self.view.set(ReconciliationView::Idle);
    }

    pub(super) fn record_check_result(
        &self,
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) {
        match build_reconciliation_snapshot(preflight, outcomes, generation, epoch) {
            Some(snapshot) => self.snapshot.set(Some(snapshot)),
            None => self.reset(),
        }
    }
}

impl DiscoveryUi {
    pub(super) fn reconciliation_view(&self) -> Signal<ReconciliationView> {
        self.reconciliation.view
    }

    fn reconciliation_snapshot_is_current(&self, snapshot: &ReconciliationSnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.generation != 0
            && snapshot.epoch != 0
            && snapshot.generation == self.generation.get()
            && snapshot.epoch == self.epoch.get()
            && self.active_ticket.get().is_none()
    }

    fn other_views_idle_for_reconciliation(&self) -> bool {
        matches!(self.migration_intent.view.get(), MigrationIntentView::Idle)
            && self.migration_intent.ticket.get().is_none()
            && matches!(self.legacy_preview.view.get(), LegacyPreviewView::Idle)
            && self.legacy_preview.ticket.get().is_none()
            && matches!(self.creation_view.get(), CreationView::Idle)
            && matches!(self.observation_view.get(), ObservationView::Idle)
    }

    fn all_views_idle_for_reconciliation(&self) -> bool {
        matches!(self.reconciliation.view.get(), ReconciliationView::Idle)
            && self.reconciliation.ticket.get().is_none()
            && self.other_views_idle_for_reconciliation()
    }

    pub(super) fn can_offer_reconciliation_review(&self) -> bool {
        if !self.all_views_idle_for_reconciliation() {
            return false;
        }
        // Read the reactive snapshot/stamp signals before the non-reactive
        // shared-lease atomic so a check completion re-runs this condition.
        let Some(snapshot) = self.reconciliation.snapshot.get() else {
            return false;
        };
        if !self.reconciliation_snapshot_is_current(&snapshot) {
            return false;
        }
        if self.epoch_overflow.get() || !self.worker_available_for_reconciliation() {
            return false;
        }
        PendingMigrationBinding::from_checked_pending(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        )
        .is_ok()
    }

    fn worker_available_for_reconciliation(&self) -> bool {
        !self.worker_occupied.load(Ordering::Acquire)
    }

    fn show_reconciliation_outcome(
        &self,
        paths: ReconciliationPaths,
        outcome: ReconciliationOutcome,
    ) {
        self.reconciliation.ticket.set(None);
        self.reconciliation
            .view
            .set(ReconciliationView::Outcome(paths, outcome));
    }

    pub(super) fn begin_reconciliation_review(&self) {
        if !matches!(self.reconciliation.view.get(), ReconciliationView::Idle)
            || !self.new_view_idle()
        {
            return;
        }
        let Some(snapshot) = self.reconciliation.snapshot.get() else {
            return;
        };
        let binding = match PendingMigrationBinding::from_checked_pending(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        ) {
            Ok(binding) => binding,
            Err(_) => {
                let paths = fallback_paths(&snapshot.preflight);
                self.reconciliation.reset();
                self.show_reconciliation_outcome(paths, ReconciliationOutcome::Stale);
                return;
            }
        };
        let paths = paths_from_binding(&binding);
        if self.epoch_overflow.get() {
            self.reconciliation.snapshot.set(None);
            self.show_reconciliation_outcome(paths, ReconciliationOutcome::EpochExhausted);
            return;
        }
        if !self.reconciliation_snapshot_is_current(&snapshot)
            || !self.other_views_idle_for_reconciliation()
        {
            self.reconciliation.snapshot.set(None);
            self.show_reconciliation_outcome(paths, ReconciliationOutcome::Stale);
            return;
        }
        let Some(new_epoch) = self.epoch.get().checked_add(1) else {
            self.epoch_overflow.set(true);
            self.reconciliation.snapshot.set(None);
            self.show_reconciliation_outcome(paths, ReconciliationOutcome::EpochExhausted);
            return;
        };
        let binding = match binding.with_invalidation_epoch(new_epoch) {
            Ok(binding) => binding,
            Err(_) => {
                self.reconciliation.snapshot.set(None);
                self.show_reconciliation_outcome(paths, ReconciliationOutcome::EpochExhausted);
                return;
            }
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.reconciliation.snapshot.set(None);
            self.show_reconciliation_outcome(paths, ReconciliationOutcome::Busy);
            return;
        };
        // Reuse the migration-intent monotonic counter: one shared ops
        // sequence across intent and review tickets, with no new seed.
        let Some(ticket) = self.migration_intent.counter.get().checked_add(1) else {
            drop(lease);
            self.reconciliation.snapshot.set(None);
            self.show_reconciliation_outcome(paths, ReconciliationOutcome::TicketExhausted);
            return;
        };
        let generation = snapshot.generation;
        self.epoch.set(new_epoch);
        self.migration_intent.counter.set(ticket);
        self.reconciliation.snapshot.set(None);
        self.reconciliation.ticket.set(Some(ticket));
        self.reconciliation
            .view
            .set(ReconciliationView::Running(paths.clone()));

        let port: SharedMarkerSlotPort = self.reconciliation.marker_slot.clone();
        // Worker boundary: only the validated binding, port, ticket and shared
        // worker lease cross into the blocking closure. No signal, component
        // or toolkit object crosses it.
        let worker = blocking(move || {
            let _lease = lease;
            let outcome: MigrationReviewOutcome =
                inspect_pending_migration(&binding, port.as_ref());
            (ticket, outcome)
        });
        let reconciliation = self.reconciliation.clone();
        let current_epoch = self.epoch;
        let current_generation = self.generation;
        let epoch_overflow = self.epoch_overflow;
        // The result task is owned by the long-lived App component rather than
        // the transient panel branch that spawned it.
        self.task_owner.run(|| {
            spawn(async move {
                let (outcome_ticket, result) = match worker.await {
                    Ok((worker_ticket, outcome)) => (worker_ticket, Ok(outcome)),
                    Err(_) => (ticket, Err(())),
                };
                if reconciliation.ticket.get() != Some(outcome_ticket)
                    || current_epoch.get() != new_epoch
                    || current_generation.get() != generation
                    || epoch_overflow.get()
                    || !matches!(reconciliation.view.get(), ReconciliationView::Running(_))
                {
                    return;
                }
                let outcome = match result {
                    Ok(outcome) => ReconciliationOutcome::from_migration(outcome),
                    Err(()) => ReconciliationOutcome::WorkerFailed,
                };
                reconciliation.ticket.set(None);
                reconciliation
                    .view
                    .set(ReconciliationView::Outcome(paths, outcome));
            });
        });
    }

    pub(super) fn recheck_after_reconciliation(&self) {
        if matches!(
            self.reconciliation.view.get(),
            ReconciliationView::Outcome(..)
        ) {
            // open() invalidates first (clears the review snapshot/ticket/view
            // and advances the epoch) and then starts a fresh read-only check.
            self.open();
        }
    }
}
