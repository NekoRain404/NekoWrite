//! Read-only startup data-location discovery UI and ticket lifecycle.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_migration::preflight::{
    MIGRATION_MARKER_ID, MIGRATION_MARKER_LABEL, Preflight, PreflightError, PreflightSummary,
};
use nekooffice_migration::{CandidateStatus, StartupPlan, discover_read_only};
use nsh_core::{
    element::{blocking, spawn},
    prelude::*,
};

use super::SharedProbe;

const CHECKING_SUMMARY: &str = "Checking data locations…";

fn summary_text(summary: PreflightSummary) -> &'static str {
    match summary {
        PreflightSummary::Indeterminate => {
            "Cannot determine migration status. Nothing was changed."
        }
        PreflightSummary::ReconciliationRequired => {
            "A migration may be unfinished. Reconcile before proceeding."
        }
        PreflightSummary::ConflictCheckRequired => {
            "Both locations exist. Verify them before any migration."
        }
        PreflightSummary::NewLocationNeedsVerification => {
            "The proposed location exists and still needs verification."
        }
        PreflightSummary::LegacyLocationNeedsMigrationReview => {
            "Review migration from the legacy location to the proposed location. Nothing will be copied now."
        }
        PreflightSummary::CheckedTargetsAbsent => {
            "None of the checked entries were found. Other data may still exist."
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RowStatus {
    Checking,
    Absent,
    PresentUnverified,
    Failed(String),
}

impl RowStatus {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Absent => "absent",
            Self::PresentUnverified => "present-unverified",
            Self::Failed(_) => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PanelRow {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: String,
    pub(super) status: RowStatus,
}

fn configuration_row(plan: &StartupPlan, error: &PreflightError) -> PanelRow {
    // Keep the original configuration failure's path and message when there
    // is one; validation-only failures still name the rejected plan.
    let (path, detail) = match &plan.configuration_failure {
        Some(failure) => (failure.display_path(), failure.message()),
        None => (String::new(), error.to_string()),
    };
    PanelRow {
        id: "config".to_owned(),
        label: "Data location configuration".to_owned(),
        path,
        status: RowStatus::Failed(detail),
    }
}

fn preflight_rows(plan: &StartupPlan, preflight: &Preflight) -> Vec<PanelRow> {
    preflight
        .targets()
        .into_iter()
        .map(|target| {
            let label = if target.id == MIGRATION_MARKER_ID {
                MIGRATION_MARKER_LABEL.to_owned()
            } else {
                plan.candidates
                    .iter()
                    .find(|candidate| candidate.id == target.id)
                    .map_or_else(
                        || target.id.to_owned(),
                        |candidate| candidate.label.to_owned(),
                    )
            };
            PanelRow {
                id: target.id.to_owned(),
                label,
                path: target.root.escaped_display(),
                status: RowStatus::Checking,
            }
        })
        .collect()
}

fn failed_rows(rows: &[PanelRow], detail: &str) -> Vec<PanelRow> {
    rows.iter()
        .map(|row| PanelRow {
            status: RowStatus::Failed(detail.to_owned()),
            ..row.clone()
        })
        .collect()
}

// Tokio blocking work cannot be aborted once it has started (`JoinHandle::abort`
// does not stop it). One try-acquired lease bounds in-flight workers; RAII
// releases the slot on normal return, error or panic.
struct WorkerLease(Arc<AtomicBool>);

impl WorkerLease {
    fn try_acquire(occupied: &Arc<AtomicBool>) -> Option<Self> {
        occupied
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            .then(|| Self(Arc::clone(occupied)))
    }
}

impl Drop for WorkerLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub(super) struct DiscoveryUi {
    // `Preflight::from_plan` is the single plan validator: Ok owns the three
    // probe targets and summary classification, Err shows a configuration row
    // and never probes.
    preflight: Option<Preflight>,
    initial_rows: Vec<PanelRow>,
    config_row: Option<PanelRow>,
    probe: SharedProbe,
    rows: Signal<Vec<PanelRow>>,
    summary: Signal<String>,
    generation: Signal<u64>,
    active_ticket: Signal<Option<u64>>,
    retry_active: Signal<bool>,
    worker_occupied: Arc<AtomicBool>,
    // Events inside a `when` branch run under that branch's owner, which is
    // disposed as soon as the panel replaces the Home branch. The result
    // task must belong to the long-lived App component instead.
    task_owner: Owner,
}

impl DiscoveryUi {
    pub(super) fn new(plan: StartupPlan, probe: SharedProbe, initial_generation: u64) -> Self {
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
            summary_text(PreflightSummary::Indeterminate)
        } else {
            CHECKING_SUMMARY
        };
        Self {
            preflight,
            initial_rows,
            config_row,
            probe,
            rows,
            summary: signal(summary.to_owned()),
            generation: signal(initial_generation),
            active_ticket: signal(None),
            retry_active: signal(false),
            worker_occupied: Arc::new(AtomicBool::new(false)),
            task_owner: Owner::current(),
        }
    }

    pub(super) fn rows(&self) -> Signal<Vec<PanelRow>> {
        self.rows
    }

    pub(super) fn summary(&self) -> Signal<String> {
        self.summary
    }

    pub(super) fn open(&self) {
        // A repeated open/check press while a ticket is live is a duplicate
        // click, not a Retry: it launches no extra worker.
        if self.active_ticket.get().is_some() {
            return;
        }
        self.invalidate();
        if self.preflight.is_none() {
            self.show_configuration_failure();
            return;
        }
        self.rows.set(self.initial_rows.clone());
        self.summary.set(CHECKING_SUMMARY.to_owned());
        self.launch(false);
    }

    pub(super) fn retry(&self) {
        if self.preflight.is_none() {
            self.invalidate();
            self.show_configuration_failure();
            return;
        }
        // The first explicit Retry replaces the in-flight ticket (generation
        // moves on and the old result is stale) but fails fast if its worker
        // still holds the single slot. Repeats while that retry ticket is
        // active are duplicate clicks and launch no extra worker.
        if self.active_ticket.get().is_some() && self.retry_active.get() {
            return;
        }
        self.launch(true);
    }

    pub(super) fn invalidate(&self) {
        self.active_ticket.set(None);
        self.retry_active.set(false);
    }

    fn show_configuration_failure(&self) {
        if let Some(row) = &self.config_row {
            self.rows.set(vec![row.clone()]);
        }
        self.summary
            .set(summary_text(PreflightSummary::Indeterminate).to_owned());
    }

    fn launch(&self, is_retry: bool) {
        if !is_retry && self.active_ticket.get().is_some() {
            return;
        }
        let Some(preflight) = &self.preflight else {
            self.invalidate();
            self.show_configuration_failure();
            return;
        };
        let Some(next) = self.generation.get().checked_add(1) else {
            self.invalidate();
            self.rows.set(failed_rows(
                &self.initial_rows,
                "ticket generation overflow",
            ));
            self.summary
                .set(summary_text(PreflightSummary::Indeterminate).to_owned());
            return;
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.generation.set(next);
            self.invalidate();
            self.rows.set(failed_rows(
                &self.initial_rows,
                "previous read-only check still finishing",
            ));
            self.summary
                .set(summary_text(PreflightSummary::Indeterminate).to_owned());
            return;
        };
        self.generation.set(next);
        self.active_ticket.set(Some(next));
        self.retry_active.set(is_retry);
        self.rows.set(self.initial_rows.clone());
        self.summary.set(CHECKING_SUMMARY.to_owned());

        let targets = preflight.targets();
        let preflight = preflight.clone();
        let probe = Arc::clone(&self.probe);
        let ticket = next;
        // Worker boundary: only candidate IDs/paths, the ticket, probe
        // handle and worker lease cross into the blocking closure. No signal,
        // component or toolkit object crosses it.
        let worker = blocking(move || {
            let _lease = lease;
            let outcomes = discover_read_only(&targets, probe.as_ref());
            (ticket, outcomes)
        });
        let active_ticket = self.active_ticket;
        let generation = self.generation;
        let retry_active = self.retry_active;
        let rows = self.rows;
        let summary = self.summary;
        // The spawned future returns to the engine thread; before touching
        // UI signals it checks that both the monotonic generation and the
        // live ticket still match this worker.
        self.task_owner.run(|| {
            spawn(async move {
                let (outcome_ticket, result) = match worker.await {
                    Ok((worker_ticket, outcomes)) => (worker_ticket, Ok(outcomes)),
                    Err(error) => (ticket, Err(format!("worker failed: {error}"))),
                };
                if active_ticket.get() != Some(outcome_ticket) || generation.get() != outcome_ticket
                {
                    return;
                }
                match result {
                    Ok(outcomes) => {
                        let updated = rows
                            .get_untracked()
                            .into_iter()
                            .map(|mut row| {
                                if let Some(outcome) = outcomes
                                    .iter()
                                    .find(|outcome| outcome.id == row.id.as_str())
                                {
                                    row.status = match &outcome.status {
                                        CandidateStatus::Absent => RowStatus::Absent,
                                        CandidateStatus::PresentUnverified => {
                                            RowStatus::PresentUnverified
                                        }
                                        CandidateStatus::Failed(detail) => {
                                            RowStatus::Failed(detail.clone())
                                        }
                                    };
                                }
                                row
                            })
                            .collect();
                        rows.set(updated);
                        summary.set(summary_text(preflight.summary(&outcomes)).to_owned());
                    }
                    Err(message) => {
                        let updated = rows
                            .get_untracked()
                            .into_iter()
                            .map(|mut row| {
                                if row.status == RowStatus::Checking {
                                    row.status = RowStatus::Failed(message.clone());
                                }
                                row
                            })
                            .collect();
                        rows.set(updated);
                        summary.set(summary_text(PreflightSummary::Indeterminate).to_owned());
                    }
                }
                active_ticket.set(None);
                retry_active.set(false);
            });
        });
    }
}
