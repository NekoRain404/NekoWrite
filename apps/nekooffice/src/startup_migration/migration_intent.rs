//! Pending migration intent confirmation lifecycle: visibility guards, confirm
//! surface state, single-worker create-only recording, cancellation and
//! retry-free outcome presentation. All OS effects stay behind the injected
//! marker slot port.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use nekooffice_migration::escape_inventory_display;
use nekooffice_migration::migration_intent::{
    CancelFlag, MIGRATION_INTENT_CONFIRMATION_VERSION, MarkerSlotPort, MigrationIntentBinding,
    MigrationIntentOutcome, record_migration_intent,
};
use nsh_core::{
    element::{Signal, blocking, spawn},
    prelude::*,
};

use super::SharedMarkerSlotPort;
use super::discovery::DiscoveryUi;
use super::legacy_preview::LegacyInventorySnapshot;
use super::legacy_preview_result::LegacyPreviewView;
use super::migration_intent_result::{
    ConfirmView, MigrationIntentView, attempt_id_for_ticket, confirmation_gate,
};
use super::root_creation_result::{CreationView, ObservationView};
use super::worker_slot::WorkerLease;

#[derive(Clone)]
pub(super) struct MigrationIntentState {
    pub(super) view: Signal<MigrationIntentView>,
    pub(super) ticket: Signal<Option<u64>>,
    pub(super) counter: Signal<u64>,
    pub(super) cancel_requested: Signal<bool>,
    pub(super) cancel: Arc<Mutex<Option<CancelFlag>>>,
    pub(super) marker_slot: SharedMarkerSlotPort,
}

impl MigrationIntentState {
    pub(super) fn new(marker_slot: SharedMarkerSlotPort, ticket_seed: u64) -> Self {
        Self {
            view: signal(MigrationIntentView::Idle),
            ticket: signal(None),
            counter: signal(ticket_seed),
            cancel_requested: signal(false),
            cancel: Arc::new(Mutex::new(None)),
            marker_slot,
        }
    }

    /// Invalidation cancels any in-flight write flag, drops the ticket and
    /// returns to Idle before the epoch advances, so late results fail guards.
    pub(super) fn reset(&self) {
        if let Ok(mut slot) = self.cancel.lock()
            && let Some(flag) = slot.take()
        {
            flag.cancel();
        }
        self.ticket.set(None);
        self.cancel_requested.set(false);
        self.view.set(MigrationIntentView::Idle);
    }

    pub(super) fn request_cancel(&self) {
        if let Ok(slot) = self.cancel.lock()
            && let Some(flag) = slot.as_ref()
        {
            flag.cancel();
        }
        self.cancel_requested.set(true);
    }
}

impl DiscoveryUi {
    pub(super) fn migration_intent_view(&self) -> Signal<MigrationIntentView> {
        self.migration_intent.view
    }

    pub(super) fn migration_intent_cancel_requested(&self) -> Signal<bool> {
        self.migration_intent.cancel_requested
    }

    fn storage_lease_available(&self) -> bool {
        !self.worker_occupied.load(Ordering::Acquire)
    }

    fn intent_snapshot_current(&self, snapshot: &LegacyInventorySnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.generation != 0
            && snapshot.epoch != 0
            && snapshot.generation == self.generation.get()
            && snapshot.epoch == self.epoch.get()
            && self.active_ticket.get().is_none()
    }

    fn other_views_idle(&self) -> bool {
        matches!(self.legacy_preview.view.get(), LegacyPreviewView::Idle)
            && self.legacy_preview.ticket.get().is_none()
            && matches!(self.creation_view.get(), CreationView::Idle)
            && matches!(self.observation_view.get(), ObservationView::Idle)
    }

    pub(super) fn can_offer_migration_intent(&self) -> bool {
        if !matches!(self.migration_intent.view.get(), MigrationIntentView::Idle) {
            return false;
        }
        if !self.other_views_idle() || !self.storage_lease_available() {
            return false;
        }
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            return false;
        };
        if !self.intent_snapshot_current(&snapshot) {
            return false;
        }
        // Re-prove the fixed role order, per-role statuses and marker-absent
        // condition instead of trusting only the summary or snapshot shape.
        MigrationIntentBinding::from_checked_legacy(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        )
        .is_ok()
    }

    fn show_migration_intent_outcome(&self, outcome: MigrationIntentOutcome) {
        self.migration_intent.ticket.set(None);
        self.migration_intent.cancel_requested.set(false);
        self.migration_intent
            .view
            .set(MigrationIntentView::Outcome(outcome));
    }

    pub(super) fn begin_migration_intent_confirmation(&self) {
        if !self.can_offer_migration_intent() || !self.new_view_idle() {
            return;
        }
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            return;
        };
        let binding = match MigrationIntentBinding::from_checked_legacy(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        ) {
            Ok(binding) => binding,
            Err(_) => {
                self.legacy_preview.reset();
                self.show_migration_intent_outcome(MigrationIntentOutcome::MalformedResult);
                return;
            }
        };
        let record_bytes = binding.record_bytes();
        if !confirmation_gate(MIGRATION_INTENT_CONFIRMATION_VERSION, &record_bytes) {
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::MalformedResult);
            return;
        }
        if !self.intent_snapshot_current(&snapshot) {
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::Stale);
            return;
        }
        let confirm = ConfirmView::new(
            escape_inventory_display(binding.source_raw()),
            escape_inventory_display(binding.target_raw()),
            escape_inventory_display(binding.marker_raw()),
        );
        self.migration_intent
            .view
            .set(MigrationIntentView::Confirm(confirm));
    }

    pub(super) fn cancel_migration_intent_confirmation(&self) {
        if matches!(
            self.migration_intent.view.get(),
            MigrationIntentView::Confirm(_)
        ) {
            // Confirm Cancel only returns to the check surface: snapshot and
            // epoch stay untouched and nothing is written.
            self.migration_intent.view.set(MigrationIntentView::Idle);
        }
    }

    pub(super) fn request_migration_intent_cancel(&self) {
        if matches!(
            self.migration_intent.view.get(),
            MigrationIntentView::Running
        ) {
            self.migration_intent.request_cancel();
        }
    }

    pub(super) fn confirm_migration_intent(&self) {
        let MigrationIntentView::Confirm(confirm) = self.migration_intent.view.get() else {
            return;
        };
        let Some(snapshot) = self.legacy_preview.snapshot.get() else {
            self.show_migration_intent_outcome(MigrationIntentOutcome::Stale);
            return;
        };
        if !self.intent_snapshot_current(&snapshot) || !self.other_views_idle() {
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::Stale);
            return;
        }
        let binding = match MigrationIntentBinding::from_checked_legacy(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            snapshot.epoch,
        ) {
            Ok(binding) => binding,
            Err(_) => {
                self.legacy_preview.reset();
                self.show_migration_intent_outcome(MigrationIntentOutcome::MalformedResult);
                return;
            }
        };
        let record_bytes = binding.record_bytes();
        if !confirmation_gate(&confirm.confirmation_version, &record_bytes) {
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::MalformedResult);
            return;
        }
        let Some(new_epoch) = self.epoch.get().checked_add(1) else {
            self.epoch_overflow.set(true);
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::EpochExhausted);
            return;
        };
        let binding = match binding.with_invalidation_epoch(new_epoch) {
            Ok(binding) => binding,
            Err(_) => {
                self.legacy_preview.reset();
                self.show_migration_intent_outcome(MigrationIntentOutcome::EpochExhausted);
                return;
            }
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::Busy);
            return;
        };
        let Some(ticket) = self.migration_intent.counter.get().checked_add(1) else {
            drop(lease);
            self.legacy_preview.reset();
            self.show_migration_intent_outcome(MigrationIntentOutcome::TicketExhausted);
            return;
        };
        let cancel_flag = CancelFlag::new();
        match self.migration_intent.cancel.lock() {
            Ok(mut slot) => *slot = Some(cancel_flag.clone()),
            Err(_) => {
                drop(lease);
                self.legacy_preview.reset();
                self.show_migration_intent_outcome(MigrationIntentOutcome::MalformedResult);
                return;
            }
        }
        let attempt_id = attempt_id_for_ticket(ticket);
        let request = binding.slot_request().clone();
        self.epoch.set(new_epoch);
        self.legacy_preview.reset();
        self.migration_intent.counter.set(ticket);
        self.migration_intent.ticket.set(Some(ticket));
        self.migration_intent.cancel_requested.set(false);
        self.migration_intent.view.set(MigrationIntentView::Running);

        let slot: Arc<dyn MarkerSlotPort> = Arc::clone(&self.migration_intent.marker_slot);
        let worker_cancel = cancel_flag.clone();
        let generation = snapshot.generation;
        // Worker boundary: no signal, component or toolkit object crosses;
        // the binding carries only validated raw paths and generation/epoch.
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = record_migration_intent(
                &binding,
                &request,
                &record_bytes,
                attempt_id,
                slot.as_ref(),
                &worker_cancel,
            );
            (ticket, outcome)
        });
        let intent_state = self.migration_intent.clone();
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
                if intent_state.ticket.get() != Some(outcome_ticket)
                    || current_epoch.get() != new_epoch
                    || current_generation.get() != generation
                    || epoch_overflow.get()
                    || !matches!(intent_state.view.get(), MigrationIntentView::Running)
                {
                    return;
                }
                if let Ok(mut slot) = intent_state.cancel.lock() {
                    *slot = None;
                }
                let outcome = match result {
                    Ok(outcome) => outcome,
                    Err(()) => MigrationIntentOutcome::WorkerFailed,
                };
                intent_state.ticket.set(None);
                intent_state.cancel_requested.set(false);
                intent_state.view.set(MigrationIntentView::Outcome(outcome));
            });
        });
    }

    pub(super) fn recheck_after_migration_intent(&self) {
        if matches!(
            self.migration_intent.view.get(),
            MigrationIntentView::Outcome(_)
        ) {
            // open() invalidates first (clears intent/preview/creation state
            // and advances the epoch) and then starts a fresh read-only check.
            self.open();
        }
    }
}
