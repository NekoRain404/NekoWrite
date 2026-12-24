//! VerifiedRoot authorization workflow: visibility, confirmation, worker,
//! cancellation, mode-aware outcomes and read-only currentness recheck.

use std::sync::Arc;

use nekooffice_migration::fresh_root::CancelFlag;
use nekooffice_migration::verified_root::{RootUseMode, VerifiedRootBinding};
use nekooffice_platform::{RootCurrentState, VerifiedRootOutcome, VerifiedRootRefusal};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::super::discovery::DiscoveryUi;
use super::super::verified_root_result::{
    VerifiedRootConfirmView, VerifiedRootOutcomeView, VerifiedRootPresentation, VerifiedRootView,
    install_outcome, map_platform_outcome,
};
use super::super::worker_slot::WorkerLease;
use super::state::VerifiedRootSnapshot;
use crate::startup_migration::root_session::RootSessionError;

impl DiscoveryUi {
    pub(crate) fn verified_root_view(&self) -> Signal<VerifiedRootView> {
        self.verified_root.view
    }

    pub(crate) fn verified_root_presentation(&self) -> Signal<VerifiedRootPresentation> {
        self.verified_root.presentation
    }

    pub(crate) fn verified_root_recheck_running(&self) -> Signal<bool> {
        self.verified_root.recheck_running
    }

    pub(crate) fn verified_root_cancel_requested(&self) -> Signal<bool> {
        self.verified_root.cancel_requested
    }

    fn offer_mode(&self, mode: RootUseMode) -> bool {
        let Some(snapshot) = self.verified_root.snapshot.get() else {
            return false;
        };
        matches!(self.verified_root.view.get(), VerifiedRootView::Idle)
            && !matches!(
                self.verified_root.presentation.get(),
                VerifiedRootPresentation::Invalid
            )
            && snapshot.mode == mode
            && self.snapshot_current(&snapshot)
            && self.old_views_idle()
            && self.worker_free()
            && self.root_session_available()
    }

    pub(crate) fn can_offer_verified_create(&self) -> bool {
        self.offer_mode(RootUseMode::CreateFresh)
    }

    pub(crate) fn can_offer_verified_verify(&self) -> bool {
        self.offer_mode(RootUseMode::VerifyExisting)
    }

    pub(crate) fn begin_verified_root_confirmation(&self, mode: RootUseMode) {
        if !matches!(self.verified_root.view.get(), VerifiedRootView::Idle) {
            return;
        }
        let Some(snapshot) = self.verified_root.snapshot.get() else {
            return;
        };
        if snapshot.mode != mode
            || !self.snapshot_current(&snapshot)
            || !self.old_views_idle()
            || !self.worker_free()
            || !self.root_session_available()
        {
            if !self.snapshot_current(&snapshot) {
                self.verified_root.snapshot.set(None);
            }
            return;
        }
        let confirm = VerifiedRootConfirmView {
            mode,
            rows: snapshot.rows,
            target: snapshot.target,
        };
        self.verified_root
            .view
            .set(VerifiedRootView::Confirm(confirm));
    }

    pub(crate) fn cancel_verified_root_confirmation(&self) {
        if matches!(self.verified_root.view.get(), VerifiedRootView::Confirm(_)) {
            self.verified_root.view.set(VerifiedRootView::Idle);
        }
    }

    pub(crate) fn request_verified_root_cancel(&self) {
        if let Ok(slot) = self.verified_root.cancel.lock()
            && let Some(flag) = slot.as_ref()
        {
            flag.cancel();
        }
        self.verified_root.cancel_requested.set(true);
    }

    fn show_verified_outcome(&self, outcome: VerifiedRootOutcomeView) {
        self.verified_root.ticket.set(None);
        self.verified_root.cancel_requested.set(false);
        self.verified_root
            .view
            .set(VerifiedRootView::Outcome(outcome));
    }

    fn binding_for(snapshot: &VerifiedRootSnapshot) -> Option<VerifiedRootBinding> {
        let result = match snapshot.mode {
            RootUseMode::CreateFresh => VerifiedRootBinding::from_checked_absent(
                &snapshot.preflight,
                &snapshot.outcomes,
                snapshot.generation,
                snapshot.epoch,
            ),
            RootUseMode::VerifyExisting => VerifiedRootBinding::from_checked_new_existing(
                &snapshot.preflight,
                &snapshot.outcomes,
                snapshot.generation,
                snapshot.epoch,
            ),
        };
        result.ok()
    }

    pub(crate) fn confirm_verified_root_authorization(&self) {
        let VerifiedRootView::Confirm(confirm) = self.verified_root.view.get() else {
            return;
        };
        let Some(snapshot) = self.verified_root.snapshot.get() else {
            self.verified_root.view.set(VerifiedRootView::Idle);
            return;
        };
        if confirm.mode != snapshot.mode
            || confirm.target != snapshot.target
            || !self.snapshot_current(&snapshot)
            || !self.old_views_idle()
        {
            if !self.snapshot_current(&snapshot) {
                self.verified_root.snapshot.set(None);
            }
            self.show_verified_outcome(VerifiedRootOutcomeView::stale());
            return;
        }
        let Some(binding) = Self::binding_for(&snapshot) else {
            self.verified_root.snapshot.set(None);
            self.show_verified_outcome(VerifiedRootOutcomeView::stale());
            return;
        };
        let Some(new_epoch) = self.epoch.get().checked_add(1) else {
            self.epoch_overflow.set(true);
            self.show_verified_outcome(VerifiedRootOutcomeView::exhausted());
            return;
        };
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            self.show_verified_outcome(VerifiedRootOutcomeView::busy());
            return;
        };
        let Some(ticket) = self.verified_root.counter.get().checked_add(1) else {
            drop(lease);
            self.show_verified_outcome(VerifiedRootOutcomeView::exhausted());
            return;
        };
        let cancel_flag = CancelFlag::new();
        if let Ok(mut slot) = self.verified_root.cancel.lock() {
            *slot = Some(cancel_flag.clone());
        } else {
            drop(lease);
            self.show_verified_outcome(VerifiedRootOutcomeView::stale());
            return;
        }
        let token = match self
            .verified_root
            .root_session
            .with(|session| session.begin_authorization())
        {
            Ok(token) => token,
            Err(error) => {
                if let Ok(mut slot) = self.verified_root.cancel.lock() {
                    *slot = None;
                }
                drop(lease);
                let outcome = match error {
                    RootSessionError::GenerationExhausted => VerifiedRootOutcomeView::exhausted(),
                    _ => VerifiedRootOutcomeView::busy(),
                };
                self.show_verified_outcome(outcome);
                return;
            }
        };
        self.verified_root.snapshot.set(None);
        self.epoch.set(new_epoch);
        self.verified_root.counter.set(ticket);
        self.verified_root.ticket.set(Some(ticket));
        self.verified_root.cancel_requested.set(false);
        self.verified_root.view.set(VerifiedRootView::Running);

        let mode = snapshot.mode;
        let target_display = snapshot.target;
        let check_generation = snapshot.generation;
        let request = binding.request().clone();
        let generation = token.generation();
        let cancellation = cancel_flag.clone();
        let port = Arc::clone(&self.verified_root.port);
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = match mode {
                RootUseMode::CreateFresh => port.create_fresh(&request, generation, &cancellation),
                RootUseMode::VerifyExisting => {
                    port.verify_existing(&request, generation, &cancellation)
                }
            };
            (ticket, mode, outcome)
        });
        let verified_root = self.verified_root.clone();
        let current_epoch = self.epoch;
        let current_generation = self.generation;
        let epoch_overflow = self.epoch_overflow;
        self.task_owner.run(move || {
            spawn(async move {
                let (outcome_ticket, mode, result) = match worker.await {
                    Ok((ticket, mode, outcome)) => (ticket, mode, Ok(outcome)),
                    Err(_) => (ticket, mode, Err(())),
                };
                if verified_root.ticket.get() != Some(outcome_ticket)
                    || current_epoch.get() != new_epoch
                    || current_generation.get() != check_generation
                    || epoch_overflow.get()
                    || !matches!(verified_root.view.get(), VerifiedRootView::Running)
                {
                    return;
                }
                let cancel_requested = verified_root.cancel_requested.get();
                if let Ok(mut slot) = verified_root.cancel.lock() {
                    *slot = None;
                }
                verified_root.ticket.set(None);
                verified_root.cancel_requested.set(false);
                let outcome = match result {
                    Err(()) => {
                        verified_root
                            .root_session
                            .with(|session| session.complete_failed(token));
                        VerifiedRootOutcomeView::worker_panic(mode)
                    }
                    Ok(VerifiedRootOutcome::Authorized(root)) => {
                        if cancel_requested {
                            verified_root.root_session.with(|session| {
                                let _ = session.complete_failed(token);
                            });
                            drop(root);
                            match mode {
                                RootUseMode::CreateFresh => {
                                    VerifiedRootOutcomeView::may_have_changed()
                                }
                                RootUseMode::VerifyExisting => VerifiedRootOutcomeView::cancelled(),
                            }
                        } else {
                            let installed = verified_root
                                .root_session
                                .with(|session| session.complete_authorized(token, root));
                            let (invalidate_root, outcome) = install_outcome(mode, installed);
                            if invalidate_root {
                                verified_root
                                    .root_session
                                    .with(|session| session.invalidate());
                                verified_root
                                    .presentation
                                    .set(VerifiedRootPresentation::Invalid);
                            } else {
                                verified_root
                                    .presentation
                                    .set(VerifiedRootPresentation::Ready {
                                        target: target_display,
                                    });
                            }
                            outcome
                        }
                    }
                    Ok(VerifiedRootOutcome::Refused(reason)) => {
                        verified_root
                            .root_session
                            .with(|session| session.complete_failed(token));
                        if reason == VerifiedRootRefusal::Cancelled {
                            VerifiedRootOutcomeView::cancelled()
                        } else {
                            VerifiedRootOutcomeView::refused(mode)
                        }
                    }
                    Ok(outcome @ VerifiedRootOutcome::MayHaveChanged)
                    | Ok(outcome @ VerifiedRootOutcome::Indeterminate) => {
                        verified_root
                            .root_session
                            .with(|session| session.complete_failed(token));
                        map_platform_outcome(mode, outcome, false)
                    }
                };
                verified_root.view.set(VerifiedRootView::Outcome(outcome));
            });
        });
    }

    pub(crate) fn recheck_verified_root_from_settings(&self) {
        // Best-effort by design: if the shared worker slot is occupied, this
        // stale-write recheck is skipped and only a later fresh check recovers.
        self.recheck_verified_root();
    }

    /// Root-unsafe settings failure: clear the VerifiedRoot workflow snapshot
    /// and pending ticket, invalidate the session handle and hide Ready in one
    /// place so the root UI cannot remain Ready while `current()` is gone.
    pub(crate) fn invalidate_verified_root_for_settings(&self) {
        self.verified_root.reset_workflow();
        self.verified_root
            .root_session
            .with(|session| session.invalidate());
        self.verified_root.recheck_running.set(false);
        self.verified_root
            .presentation
            .set(VerifiedRootPresentation::Invalid);
    }

    pub(crate) fn recheck_verified_root(&self) {
        if !self.can_recheck_verified_root() {
            return;
        }
        let Some(lease) = WorkerLease::try_acquire(&self.worker_occupied) else {
            return;
        };
        let Ok(recheck) = self
            .verified_root
            .root_session
            .with(|session| session.begin_recheck())
        else {
            drop(lease);
            return;
        };
        let token = recheck.token;
        let root = recheck.root;
        self.verified_root.recheck_running.set(true);
        let port = Arc::clone(&self.verified_root.port);
        let worker = blocking(move || {
            let _lease = lease;
            let state = port.check_current(&root);
            (token, root, state)
        });
        let verified_root = self.verified_root.clone();
        self.task_owner.run(move || {
            spawn(async move {
                let state = match worker.await {
                    Ok((token, root, state)) => verified_root
                        .root_session
                        .with(|session| session.complete_recheck(token, root, state)),
                    Err(_) => verified_root
                        .root_session
                        .with(|session| session.fail_recheck()),
                };
                verified_root.recheck_running.set(false);
                if state == RootCurrentState::Stale {
                    verified_root.snapshot.set(None);
                    verified_root.ticket.set(None);
                    verified_root.cancel_requested.set(false);
                    verified_root.view.set(VerifiedRootView::Idle);
                    verified_root
                        .presentation
                        .set(VerifiedRootPresentation::Invalid);
                }
            });
        });
    }
}
