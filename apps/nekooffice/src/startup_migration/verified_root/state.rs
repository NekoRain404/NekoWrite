//! Reactive workflow state for VerifiedRoot authorization plus the single
//! RootSession handle shared with future consumers.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use nekooffice_migration::fresh_root::CancelFlag;
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::verified_root::{RootUseMode, VerifiedRootBinding};
use nekooffice_migration::{CandidateOutcome, PreflightSummary};
use nsh_core::prelude::*;

use super::super::discovery::DiscoveryUi;
use super::super::legacy_preview_result::LegacyPreviewView;
use super::super::location_rows::PanelRow;
use super::super::migration_intent_result::MigrationIntentView;
use super::super::reconciliation::ReconciliationView;
use super::super::root_creation_result::{CreationView, ObservationView};
use super::super::verified_root_ports::SharedVerifiedRootPort;
use super::super::verified_root_result::{VerifiedRootPresentation, VerifiedRootView};
use crate::startup_migration::root_session::RootSession;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VerifiedRootSnapshot {
    pub(crate) preflight: Preflight,
    pub(crate) outcomes: Vec<CandidateOutcome>,
    pub(crate) generation: u64,
    pub(crate) epoch: u64,
    pub(crate) mode: RootUseMode,
    pub(crate) rows: Vec<PanelRow>,
    pub(crate) target: String,
}

pub(crate) fn build_snapshot(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
    rows: Vec<PanelRow>,
) -> Option<VerifiedRootSnapshot> {
    if generation == 0 || epoch == 0 {
        return None;
    }
    let mode = match preflight.summary(outcomes) {
        PreflightSummary::CheckedTargetsAbsent => {
            VerifiedRootBinding::from_checked_absent(preflight, outcomes, generation, epoch)
                .ok()?;
            RootUseMode::CreateFresh
        }
        PreflightSummary::NewLocationNeedsVerification => {
            VerifiedRootBinding::from_checked_new_existing(preflight, outcomes, generation, epoch)
                .ok()?;
            RootUseMode::VerifyExisting
        }
        _ => return None,
    };
    let target = preflight
        .targets()
        .into_iter()
        .next()?
        .root
        .escaped_display();
    Some(VerifiedRootSnapshot {
        preflight: preflight.clone(),
        outcomes: outcomes.to_vec(),
        generation,
        epoch,
        mode,
        rows,
        target,
    })
}

#[derive(Clone)]
pub(crate) struct VerifiedRootState {
    pub(crate) snapshot: Signal<Option<VerifiedRootSnapshot>>,
    pub(crate) view: Signal<VerifiedRootView>,
    pub(crate) ticket: Signal<Option<u64>>,
    pub(crate) counter: Signal<u64>,
    pub(crate) cancel_requested: Signal<bool>,
    pub(crate) cancel: Arc<Mutex<Option<CancelFlag>>>,
    pub(crate) root_session: Stored<RootSession>,
    pub(crate) port: SharedVerifiedRootPort,
    pub(crate) presentation: Signal<VerifiedRootPresentation>,
    pub(crate) recheck_running: Signal<bool>,
}

impl VerifiedRootState {
    pub(crate) fn new(
        port: SharedVerifiedRootPort,
        root_session: Stored<RootSession>,
        ticket_seed: u64,
    ) -> Self {
        Self {
            snapshot: signal(None),
            view: signal(VerifiedRootView::Idle),
            ticket: signal(None),
            counter: signal(ticket_seed),
            cancel_requested: signal(false),
            cancel: Arc::new(Mutex::new(None)),
            root_session,
            port,
            presentation: signal(VerifiedRootPresentation::Never),
            recheck_running: signal(false),
        }
    }

    /// Clear the authorization workflow only; an installed root and an
    /// in-flight read-only recheck stay owned by RootSession.
    pub(crate) fn reset_workflow(&self) {
        if let Ok(mut slot) = self.cancel.lock()
            && let Some(flag) = slot.take()
        {
            flag.cancel();
        }
        self.snapshot.set(None);
        self.ticket.set(None);
        self.cancel_requested.set(false);
        self.view.set(VerifiedRootView::Idle);
        self.root_session.with(|session| session.cancel_pending());
    }

    pub(crate) fn clear_snapshot(&self) {
        self.snapshot.set(None);
    }

    pub(crate) fn record_check_result(
        &self,
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
        rows: Vec<PanelRow>,
    ) {
        let snapshot = build_snapshot(preflight, outcomes, generation, epoch, rows);
        if snapshot.is_some() {
            self.root_session
                .with(|session| session.clear_invalid_after_fresh_check());
            if matches!(
                self.presentation.get_untracked(),
                VerifiedRootPresentation::Invalid
            ) {
                self.presentation.set(VerifiedRootPresentation::Never);
            }
        }
        self.snapshot.set(snapshot);
    }
}

impl DiscoveryUi {
    pub(crate) fn new_view_idle(&self) -> bool {
        matches!(self.verified_root.view.get(), VerifiedRootView::Idle)
    }

    pub(crate) fn old_views_idle(&self) -> bool {
        matches!(self.creation_view.get(), CreationView::Idle)
            && matches!(self.observation_view.get(), ObservationView::Idle)
            && matches!(self.legacy_preview.view.get(), LegacyPreviewView::Idle)
            && matches!(self.migration_intent.view.get(), MigrationIntentView::Idle)
            && matches!(self.reconciliation.view.get(), ReconciliationView::Idle)
            && self.creation_ticket.get().is_none()
            && self.observation_ticket.get().is_none()
            && self.legacy_preview.ticket.get().is_none()
            && self.migration_intent.ticket.get().is_none()
            && self.reconciliation.ticket.get().is_none()
    }

    pub(crate) fn worker_free(&self) -> bool {
        !self.worker_occupied.load(Ordering::Acquire)
    }

    pub(crate) fn root_session_available(&self) -> bool {
        self.verified_root.root_session.with(|session| {
            session.current().is_none()
                && !session.has_pending()
                && !session.is_rechecking()
                && !session.is_invalid()
        }) && !matches!(
            self.verified_root.presentation.get(),
            VerifiedRootPresentation::Invalid
        )
    }

    pub(crate) fn snapshot_current(&self, snapshot: &VerifiedRootSnapshot) -> bool {
        !self.epoch_overflow.get()
            && snapshot.generation != 0
            && snapshot.epoch != 0
            && snapshot.generation == self.generation.get()
            && snapshot.epoch == self.epoch.get()
            && self.active_ticket.get().is_none()
            && self.verified_root.ticket.get().is_none()
    }
}

impl DiscoveryUi {
    pub(crate) fn can_recheck_verified_root(&self) -> bool {
        !self.verified_root.recheck_running.get()
            && self.worker_free()
            && matches!(
                self.verified_root.presentation.get(),
                VerifiedRootPresentation::Ready { .. }
            )
            && self
                .verified_root
                .root_session
                .with(|session| session.current().is_some() && !session.is_rechecking())
    }

    pub(crate) fn retry_verified_root_available(&self) -> bool {
        let VerifiedRootView::Outcome(outcome) = self.verified_root.view.get() else {
            return false;
        };
        outcome.can_retry
            && self.verified_root.ticket.get().is_none()
            && self.old_views_idle()
            && self
                .verified_root
                .root_session
                .with(|session| !session.has_pending() && !session.is_rechecking())
    }

    pub(crate) fn retry_verified_root(&self) {
        if self.retry_verified_root_available() {
            self.retry_after_verified_root();
        }
    }
}
