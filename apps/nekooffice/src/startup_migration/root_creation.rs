//! Bounded creation of the single fresh data folder from a checked-absent
//! snapshot: confirmation surface, single-worker lifecycle, cancellation and
//! pure migration validation mapping. No filesystem transaction lives here.

use std::sync::Arc;

use nekooffice_migration::fresh_root::{
    CancelFlag, FreshRootBinding, FreshRootObservationBinding, FreshRootPort,
    ROOT_RECORD_SCHEMA_VERSION,
};
use nekooffice_migration::preflight::{Preflight, PreflightSummary};
use nekooffice_migration::{CandidateOutcome, CandidateStatus};
use nsh_core::element::{Signal, blocking, spawn};

use super::discovery::DiscoveryUi;
use super::location_rows::PanelRow;
use super::root_creation_result::{
    CreationOutcomeView, CreationView, ObservationOutcomeView, ObservationView, map_create_outcome,
    map_observed_outcome,
};
use super::worker_slot::WorkerLease;

pub(super) const CONFIRM_TEXT_VERSION: &str = "nko129-create-empty-root-confirm-v1";
pub(super) const CONFIRM_IMPACT_TEXT: &str = "This creates only the empty folder and its root record. No files are opened, no migration runs, and no settings, documents or services are connected.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckedAbsentSnapshot {
    pub(super) preflight: Preflight,
    pub(super) outcomes: Vec<CandidateOutcome>,
    pub(super) generation: u64,
    pub(super) epoch: u64,
    pub(super) rows: Vec<PanelRow>,
    pub(super) target_display: String,
}

pub(super) fn complete_all_absent(preflight: &Preflight, outcomes: &[CandidateOutcome]) -> bool {
    outcomes.len() == 3
        && outcomes
            .iter()
            .all(|outcome| matches!(outcome.status, CandidateStatus::Absent))
        && preflight.summary(outcomes) == PreflightSummary::CheckedTargetsAbsent
}

pub(super) fn build_checked_snapshot(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
    rows: Vec<PanelRow>,
) -> Option<CheckedAbsentSnapshot> {
    if generation == 0 || epoch == 0 || !complete_all_absent(preflight, outcomes) {
        return None;
    }
    let target_display = preflight
        .targets()
        .into_iter()
        .next()
        .map(|target| target.root.escaped_display())?;
    Some(CheckedAbsentSnapshot {
        preflight: preflight.clone(),
        outcomes: outcomes.to_vec(),
        generation,
        epoch,
        rows,
        target_display,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObservationSnapshot {
    pub(super) preflight: Preflight,
    pub(super) generation: u64,
    pub(super) epoch: u64,
}

pub(super) fn build_observation_snapshot(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
) -> Option<ObservationSnapshot> {
    if generation == 0
        || epoch == 0
        || outcomes.len() != 3
        || preflight.summary(outcomes) != PreflightSummary::NewLocationNeedsVerification
    {
        return None;
    }
    Some(ObservationSnapshot {
        preflight: preflight.clone(),
        generation,
        epoch,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ConfirmView {
    pub(super) rows: Vec<PanelRow>,
    pub(super) target: String,
}

impl DiscoveryUi {
    pub(super) fn snapshot_is_current(&self, snapshot: &CheckedAbsentSnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.epoch == self.epoch.get()
            && snapshot.generation == self.generation.get()
            && self.active_ticket.get().is_none()
    }

    pub(super) fn can_offer_create(&self) -> bool {
        let Some(snapshot) = self.snapshot.get() else {
            return false;
        };
        matches!(self.creation_view.get(), CreationView::Idle)
            && self.snapshot_is_current(&snapshot)
    }

    pub(super) fn begin_confirmation(&self) {
        if !matches!(self.creation_view.get(), CreationView::Idle) || !self.new_view_idle() {
            return;
        }
        let Some(snapshot) = self.snapshot.get() else {
            return;
        };
        if !self.snapshot_is_current(&snapshot) {
            self.snapshot.set(None);
            return;
        }
        let confirm = ConfirmView {
            rows: snapshot.rows,
            target: snapshot.target_display,
        };
        self.creation_view.set(CreationView::Confirm(confirm));
    }

    pub(super) fn cancel_confirmation(&self) {
        if matches!(self.creation_view.get(), CreationView::Confirm(_)) {
            // Returning to the check panel keeps the still-current snapshot so
            // the user may re-enter confirmation without rerunning the probe.
            self.creation_view.set(CreationView::Idle);
        }
    }

    pub(super) fn request_creation_cancel(&self) {
        if let Ok(slot) = self.creation_cancel.lock()
            && let Some(flag) = slot.as_ref()
        {
            flag.cancel();
        }
        self.creation_cancel_requested.set(true);
    }

    pub(super) fn reset_creation(&self) {
        // Cancel any in-flight create at its next adapter command boundary.
        // Its continuation is dropped by the cleared ticket and bumped epoch.
        if let Ok(mut slot) = self.creation_cancel.lock()
            && let Some(flag) = slot.take()
        {
            flag.cancel();
        }
        self.snapshot.set(None);
        self.creation_ticket.set(None);
        self.creation_cancel_requested.set(false);
        self.creation_view.set(CreationView::Idle);
        self.observation_snapshot.set(None);
        self.observation_ticket.set(None);
        self.observation_view.set(ObservationView::Idle);
    }

    fn show_creation_outcome(&self, outcome: CreationOutcomeView) {
        self.creation_ticket.set(None);
        self.creation_cancel_requested.set(false);
        self.creation_view.set(CreationView::Outcome(outcome));
    }

    pub(super) fn confirm_creation(&self) {
        if !matches!(self.creation_view.get(), CreationView::Confirm(_)) {
            return;
        }
        // Consuming the snapshot here guarantees that the same checked-absent
        // result can never authorize a second creation.
        let Some(snapshot) = self.snapshot.get() else {
            self.creation_view.set(CreationView::Idle);
            return;
        };
        self.snapshot.set(None);
        if !self.snapshot_is_current(&snapshot) || self.epoch_overflow.get() {
            self.show_creation_outcome(CreationOutcomeView::stale());
            return;
        }
        // Confirmation allocates a fresh invalidation epoch so the old absent
        // snapshot cannot be reused; checked_add keeps overflow fail-closed.
        let Some(new_epoch) = self.epoch.get().checked_add(1) else {
            self.epoch_overflow.set(true);
            self.show_creation_outcome(CreationOutcomeView::rejected(
                "Invalidation epoch overflow. No folder or record was written.",
            ));
            return;
        };
        // The binding re-proves complete unique absence and carries the
        // generation, invalidation epoch, schema and confirmation text version.
        let binding = match FreshRootBinding::from_checked_absent(
            &snapshot.preflight,
            &snapshot.outcomes,
            snapshot.generation,
            ROOT_RECORD_SCHEMA_VERSION,
            CONFIRM_TEXT_VERSION,
        )
        .and_then(|binding| binding.with_invalidation_epoch(new_epoch))
        {
            Ok(binding) => binding,
            Err(_) => {
                self.show_creation_outcome(CreationOutcomeView::binding_failed());
                return;
            }
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.show_creation_outcome(CreationOutcomeView::busy());
            return;
        };
        let Some(ticket) = self.creation_counter.get().checked_add(1) else {
            drop(lease);
            self.show_creation_outcome(CreationOutcomeView::rejected(
                "Creation ticket overflow. No folder or record was written.",
            ));
            return;
        };
        self.epoch.set(new_epoch);
        let cancel_flag = CancelFlag::new();
        match self.creation_cancel.lock() {
            Ok(mut slot) => *slot = Some(cancel_flag.clone()),
            Err(_) => {
                drop(lease);
                self.show_creation_outcome(CreationOutcomeView::rejected(
                    "Creation cancellation state is unavailable. No folder or record was written.",
                ));
                return;
            }
        }
        self.creation_counter.set(ticket);
        self.creation_ticket.set(Some(ticket));
        self.creation_cancel_requested.set(false);
        self.creation_view.set(CreationView::Running);

        let request = binding.request().clone();
        let validation_request = request.clone();
        let port: Arc<dyn FreshRootPort> = Arc::clone(&self.fresh_root);
        let worker_cancel = cancel_flag.clone();
        let epoch = new_epoch;
        let generation = snapshot.generation;
        // Worker boundary: only the request, port, per-call cancel flag and
        // worker lease cross into the blocking closure.
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = port.create(&request, &worker_cancel);
            (ticket, outcome)
        });
        let creation_ticket = self.creation_ticket;
        let creation_view = self.creation_view;
        let current_epoch = self.epoch;
        let current_generation = self.generation;
        let epoch_overflow = self.epoch_overflow;
        let cancel_requested = self.creation_cancel_requested;
        let cancel_slot = Arc::clone(&self.creation_cancel);
        self.task_owner.run(|| {
            spawn(async move {
                let (outcome_ticket, result) = match worker.await {
                    Ok((ticket, outcome)) => (ticket, Ok(outcome)),
                    Err(error) => (ticket, Err(format!("worker failed: {error}"))),
                };
                // Results return to the engine thread; a late success or
                // failure after close, navigation or Retry is dropped silently.
                if creation_ticket.get() != Some(outcome_ticket)
                    || current_epoch.get() != epoch
                    || current_generation.get() != generation
                    || epoch_overflow.get()
                    || !matches!(creation_view.get(), CreationView::Running)
                {
                    return;
                }
                if let Ok(mut slot) = cancel_slot.lock() {
                    *slot = None;
                }
                let outcome_view = match result {
                    Ok(outcome) => map_create_outcome(&binding, &validation_request, outcome),
                    Err(message) => CreationOutcomeView::worker_failed(&message),
                };
                creation_ticket.set(None);
                cancel_requested.set(false);
                creation_view.set(CreationView::Outcome(outcome_view));
            });
        });
    }
}

impl DiscoveryUi {
    pub(super) fn observation_view(&self) -> Signal<ObservationView> {
        self.observation_view
    }

    fn observation_snapshot_is_current(&self, snapshot: &ObservationSnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.epoch == self.epoch.get()
            && snapshot.generation == self.generation.get()
            && self.active_ticket.get().is_none()
    }

    pub(super) fn can_offer_observe(&self) -> bool {
        let Some(snapshot) = self.observation_snapshot.get() else {
            return false;
        };
        matches!(self.observation_view.get(), ObservationView::Idle)
            && matches!(self.creation_view.get(), CreationView::Idle)
            && self.observation_snapshot_is_current(&snapshot)
    }

    pub(super) fn begin_observation(&self) {
        if !self.can_offer_observe() || !self.new_view_idle() {
            return;
        }
        let Some(snapshot) = self.observation_snapshot.get() else {
            return;
        };
        self.observation_snapshot.set(None);
        if !self.observation_snapshot_is_current(&snapshot) {
            self.observation_view
                .set(ObservationView::Outcome(ObservationOutcomeView::stale()));
            return;
        }
        let binding = match FreshRootObservationBinding::from_preflight(&snapshot.preflight) {
            Ok(binding) => binding,
            Err(_) => {
                self.observation_view.set(ObservationView::Outcome(
                    ObservationOutcomeView::rejected(
                        "The checked locations could not be bound for read-only observation.",
                    ),
                ));
                return;
            }
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.observation_view
                .set(ObservationView::Outcome(ObservationOutcomeView::busy()));
            return;
        };
        let Some(ticket) = self.creation_counter.get().checked_add(1) else {
            drop(lease);
            self.observation_view
                .set(ObservationView::Outcome(ObservationOutcomeView::rejected(
                    "Observation ticket overflow. No folder or record was read.",
                )));
            return;
        };
        self.creation_counter.set(ticket);
        self.observation_ticket.set(Some(ticket));
        self.observation_view.set(ObservationView::Running);

        let request = binding.request().clone();
        let validation_request = request.clone();
        let port: Arc<dyn FreshRootPort> = Arc::clone(&self.fresh_root);
        let epoch = snapshot.epoch;
        let generation = snapshot.generation;
        // Observation is read-only; only the request, port and lease cross
        // the worker boundary and the result is dropped when stale.
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = port.observe(&request);
            (ticket, outcome)
        });
        let observation_ticket = self.observation_ticket;
        let observation_view = self.observation_view;
        let current_epoch = self.epoch;
        let current_generation = self.generation;
        let epoch_overflow = self.epoch_overflow;
        self.task_owner.run(|| {
            spawn(async move {
                let (outcome_ticket, result) = match worker.await {
                    Ok((outcome_ticket, outcome)) => (outcome_ticket, Ok(outcome)),
                    Err(error) => (ticket, Err(format!("worker failed: {error}"))),
                };
                if observation_ticket.get() != Some(outcome_ticket)
                    || current_epoch.get() != epoch
                    || current_generation.get() != generation
                    || epoch_overflow.get()
                    || !matches!(observation_view.get(), ObservationView::Running)
                {
                    return;
                }
                let outcome_view = match result {
                    Ok(outcome) => map_observed_outcome(&binding, &validation_request, outcome),
                    Err(message) => ObservationOutcomeView::worker_failed(&message),
                };
                observation_ticket.set(None);
                observation_view.set(ObservationView::Outcome(outcome_view));
            });
        });
    }
}
