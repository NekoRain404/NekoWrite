//! Write completion, Unknown reconciliation and Changed baseline refresh.

use super::super::status::read_only_kind;
use super::*;
use nekooffice_platform::settings::{
    SettingsCompletion, SettingsFileBaseline, SettingsFileRefusal,
};

enum SavedFollow {
    Start {
        plan: SettingsWritePlan,
        saved_ready: bool,
    },
    Settle {
        field: SettingsField,
        other_failed: Option<SettingsField>,
    },
    Inconsistent(SettingsField),
    Stale,
}

enum ChangedRefresh {
    Start(SettingsWritePlan),
    Queued {
        choice: ColorSchemeChoice,
        baseline: SettingsWriteBaseline,
    },
    Failed,
}

pub(super) fn can_retry(queue: &SettingsQueue, field: SettingsField) -> bool {
    queue.can_retry_plan_for(field)
}

impl SettingsUi {
    pub(super) fn finish_write(
        &self,
        ticket: u64,
        plan: SettingsWritePlan,
        outcome: SettingsWriteOutcome,
    ) {
        let valid = self.runtime.with(|runtime| {
            runtime.ticket == ticket
                && runtime
                    .active
                    .as_ref()
                    .is_some_and(|active| active.root_epoch == plan.root_epoch)
        });
        if !valid {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsWriteOutcome::Created { baseline }
            | SettingsWriteOutcome::Replaced { baseline } => self.finish_saved(plan, baseline),
            SettingsWriteOutcome::Unknown => self.finish_unknown(plan),
            SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot) => {
                self.enter_read_only(SettingsStatusKind::RootInvalid, true, false);
            }
            SettingsWriteOutcome::Refused(SettingsFileRefusal::UnsafeRoot) => {
                self.enter_read_only(SettingsStatusKind::RootUnsafe, false, true);
            }
            SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed) => {
                self.finish_changed(plan)
            }
            SettingsWriteOutcome::Refused(_) => {
                self.finish_refused(plan.generation, plan.root_epoch, plan.field)
            }
        }
    }

    fn finish_saved(&self, plan: SettingsWritePlan, baseline: SettingsFileBaseline) {
        let completed = self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_mut()
                .and_then(|active| active.queue.as_mut())
            else {
                return false;
            };
            queue.complete_saved(
                plan.generation,
                plan.root_epoch,
                plan.document.clone(),
                baseline,
            ) == SettingsCompletion::Saved
        });
        if completed {
            self.follow_saved(plan.field);
        }
    }

    /// Shared post-save follow-up for normal writes and reconciled candidates:
    /// continue any newer pending write, then report per-domain status.
    fn follow_saved(&self, saved_field: SettingsField) {
        let follow: SavedFollow = self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_mut()
                .and_then(|active| active.queue.as_mut())
            else {
                return SavedFollow::Stale;
            };
            let document = queue.confirmed().document.clone();
            let saved_ready = !queue
                .pending_value(saved_field)
                .is_some_and(|value| !value.matches(&document));
            if let Some(next) = queue.next_plan() {
                return SavedFollow::Start {
                    plan: next,
                    saved_ready,
                };
            }
            let pending = |field| {
                queue
                    .pending_value(field)
                    .is_some_and(|value| !value.matches(&document))
            };
            if pending(saved_field) {
                return SavedFollow::Inconsistent(saved_field);
            }
            let other = match saved_field {
                SettingsField::ColorScheme => SettingsField::Locale,
                SettingsField::Locale => SettingsField::ColorScheme,
            };
            let other_failed =
                (pending(other) && queue.failed_generation_for(other).is_none()).then_some(other);
            SavedFollow::Settle {
                field: saved_field,
                other_failed,
            }
        });
        match follow {
            SavedFollow::Start { plan, saved_ready } => {
                if saved_ready {
                    self.mark_saved_field(saved_field);
                }
                self.start_plan(plan);
            }
            SavedFollow::Settle {
                field,
                other_failed,
            } => {
                if let Some(failed) = other_failed {
                    self.mark_failed(failed, false);
                }
                self.mark_saved_field(field);
            }
            SavedFollow::Inconsistent(field) => self.mark_failed(field, false),
            SavedFollow::Stale => {}
        }
    }

    fn mark_saved_field(&self, field: SettingsField) {
        match field {
            SettingsField::ColorScheme => {
                let confirmed = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .map(|queue| queue.confirmed().document.color_scheme())
                });
                if confirmed == Some(self.choice.get_untracked()) {
                    self.set_status(SettingsStatusKind::Saved, false);
                } else {
                    self.set_status(SettingsStatusKind::Failed, false);
                }
            }
            SettingsField::Locale => {
                let confirmed = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .map(|queue| queue.confirmed().document.locale())
                });
                if confirmed == Some(self.locale.preference()) {
                    self.set_locale_status(SettingsStatusKind::Saved, false);
                } else {
                    self.set_locale_status(SettingsStatusKind::Failed, false);
                }
            }
        }
    }

    fn finish_refused(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
    ) {
        let follow = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            if queue.complete_refused(generation, root_epoch) != SettingsCompletion::Failed {
                return None;
            }
            Some((can_retry(queue, field), queue.next_plan()))
        });
        if let Some((retry, next)) = follow {
            self.mark_failed(field, retry);
            if let Some(plan) = next {
                self.start_plan(plan);
            }
        }
    }

    fn finish_changed(&self, plan: SettingsWritePlan) {
        let failed = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let epoch = active.root_epoch;
            let queue = active.queue.as_mut()?;
            Some(
                queue.complete_baseline_changed(plan.generation, epoch)
                    == SettingsCompletion::Failed,
            )
        }) == Some(true);
        if !failed {
            return;
        }
        self.mark_failed(plan.field, false);
        self.spawn_changed_refresh(plan.generation, plan.root_epoch, plan.field);
    }

    fn spawn_changed_refresh(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
    ) {
        let setup = self.runtime.with(|runtime| {
            let active = runtime.active.as_ref()?;
            runtime.ticket = runtime.ticket.wrapping_add(1);
            let cancel = SettingsCancelFlag::new();
            runtime.cancel = Some(cancel.clone());
            Some((Arc::clone(&active.guard), runtime.ticket, cancel))
        });
        let Some((guard, ticket, cancel)) = setup else {
            return;
        };
        let ui = *self;
        let worker = blocking(move || guard.read(&cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SettingsReadOutcome::Indeterminate);
                ui.finish_changed_refresh(ticket, generation, root_epoch, field, outcome);
            });
        });
    }

    fn finish_changed_refresh(
        &self,
        ticket: u64,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
        outcome: SettingsReadOutcome,
    ) {
        if !self.operation_current(ticket) {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsReadOutcome::Present { bytes, baseline } => {
                match SettingsDocument::decode(bytes.as_bytes()) {
                    Ok(document) => self.refresh_changed_document(
                        generation,
                        root_epoch,
                        field,
                        document,
                        SettingsWriteBaseline::Existing(baseline),
                    ),
                    Err(SettingsDecodeError::UnsupportedSchema) => {
                        self.enter_read_only(SettingsStatusKind::Unsupported, false, false);
                    }
                    Err(_) => self.enter_read_only(SettingsStatusKind::Corrupt, false, false),
                }
            }
            SettingsReadOutcome::Absent => self.refresh_changed_document(
                generation,
                root_epoch,
                field,
                SettingsDocument::default(),
                SettingsWriteBaseline::Absent,
            ),
            other => {
                if let Some((kind, stale, unsafe_root)) = read_only_kind(other) {
                    self.enter_read_only(kind, stale, unsafe_root);
                }
            }
        }
    }

    fn refresh_changed_document(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
        document: SettingsDocument,
        baseline: SettingsWriteBaseline,
    ) {
        let choice = document.color_scheme();
        let confirmed_locale = document.locale();
        let status_baseline = baseline.clone();
        let kind = if matches!(status_baseline, SettingsWriteBaseline::Absent) {
            SettingsStatusKind::Default
        } else {
            SettingsStatusKind::Loaded
        };
        let next = self.runtime.with(move |runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            match queue.refresh_after_changed(generation, root_epoch, document, baseline) {
                Ok(SettingsTransition::Start(plan)) => Some(ChangedRefresh::Start(plan)),
                Ok(SettingsTransition::Queued) => Some(ChangedRefresh::Queued {
                    choice,
                    baseline: status_baseline,
                }),
                Err(_) => Some(ChangedRefresh::Failed),
            }
        });
        match next {
            Some(ChangedRefresh::Start(plan)) => {
                self.adopt_refreshed_locale_if_uncontested(confirmed_locale);
                self.apply_refreshed_colour_if_uncontested(choice);
                self.sync_refreshed_field_status(field, kind);
                self.start_plan(plan);
            }
            Some(ChangedRefresh::Queued { choice, baseline }) => {
                let kind = if matches!(baseline, SettingsWriteBaseline::Absent) {
                    SettingsStatusKind::Default
                } else {
                    SettingsStatusKind::Loaded
                };
                self.adopt_refreshed_locale_if_uncontested(confirmed_locale);
                self.apply_refreshed_colour_if_uncontested(choice);
                self.sync_refreshed_field_status(field, kind);
            }
            Some(ChangedRefresh::Failed) => self.mark_failed(field, false),
            None => {}
        }
    }

    fn refreshed_field_uncontested(&self, field: SettingsField) -> bool {
        self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_ref()
                .and_then(|active| active.queue.as_ref())
            else {
                return false;
            };
            queue
                .pending_value(field)
                .is_none_or(|value| value.matches(&queue.confirmed().document))
        })
    }

    fn adopt_refreshed_locale_if_uncontested(
        &self,
        confirmed_locale: nekooffice_localization::LocalePreference,
    ) {
        if self.refreshed_field_uncontested(SettingsField::Locale) {
            self.locale.adopt_persisted(confirmed_locale);
        }
    }

    fn apply_refreshed_colour_if_uncontested(&self, choice: ColorSchemeChoice) {
        if self.refreshed_field_uncontested(SettingsField::ColorScheme) {
            self.apply_appearance(choice);
        }
    }

    fn sync_refreshed_field_status(&self, field: SettingsField, kind: SettingsStatusKind) {
        let pending = self.runtime.with(|runtime| {
            runtime
                .active
                .as_ref()
                .and_then(|active| active.queue.as_ref())
                .is_some_and(|queue| {
                    queue
                        .pending_value(field)
                        .is_some_and(|value| !value.matches(&queue.confirmed().document))
                })
        });
        if pending {
            self.mark_pending(field);
        } else {
            match field {
                SettingsField::ColorScheme => self.set_status(kind, false),
                SettingsField::Locale => self.set_locale_status(kind, false),
            }
        }
    }

    fn finish_unknown(&self, plan: SettingsWritePlan) {
        let old = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let epoch = active.root_epoch;
            let queue = active.queue.as_mut()?;
            if !queue.begin_unknown_reconcile(plan.generation, epoch) {
                return None;
            }
            Some(queue.confirmed().clone())
        });
        let Some(old) = old else {
            return;
        };
        self.set_status(SettingsStatusKind::Uncertain, false);
        self.set_locale_status(SettingsStatusKind::Uncertain, false);
        self.spawn_reconcile(plan, old);
    }

    fn spawn_reconcile(&self, plan: SettingsWritePlan, old: SettingsConfirmed) {
        let setup = self.runtime.with(|runtime| {
            let active = runtime.active.as_ref()?;
            runtime.ticket = runtime.ticket.wrapping_add(1);
            let cancel = SettingsCancelFlag::new();
            runtime.cancel = Some(cancel.clone());
            Some((Arc::clone(&active.guard), runtime.ticket, cancel))
        });
        let Some((guard, ticket, cancel)) = setup else {
            return;
        };
        let ui = *self;
        let worker = blocking(move || guard.read(&cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SettingsReadOutcome::Indeterminate);
                ui.finish_reconcile(ticket, plan, old, outcome);
            });
        });
    }

    fn finish_reconcile(
        &self,
        ticket: u64,
        plan: SettingsWritePlan,
        old: SettingsConfirmed,
        outcome: SettingsReadOutcome,
    ) {
        if !self.operation_current(ticket) {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsReadOutcome::Present { bytes, baseline } => {
                match SettingsDocument::decode(bytes.as_bytes()) {
                    Ok(document) => {
                        if document == plan.document {
                            let saved_field = plan.field;
                            if self.complete_candidate(
                                plan.generation,
                                plan.root_epoch,
                                document,
                                baseline,
                            ) {
                                self.follow_saved(saved_field);
                            }
                        } else if matches!(
                            old.baseline,
                            SettingsWriteBaseline::Existing(ref existing) if existing == &baseline
                        ) {
                            self.complete_reconciled_old(
                                plan.generation,
                                plan.root_epoch,
                                plan.field,
                            );
                        } else {
                            self.complete_unresolved(plan.generation, plan.root_epoch);
                        }
                    }
                    Err(_) => self.complete_unresolved(plan.generation, plan.root_epoch),
                }
            }
            SettingsReadOutcome::Absent => {
                if old.baseline == SettingsWriteBaseline::Absent {
                    self.complete_reconciled_old(plan.generation, plan.root_epoch, plan.field);
                } else {
                    self.complete_unresolved(plan.generation, plan.root_epoch);
                }
            }
            SettingsReadOutcome::Refused(SettingsFileRefusal::StaleRoot) => {
                self.enter_read_only(SettingsStatusKind::RootInvalid, true, false);
            }
            SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot) => {
                self.enter_read_only(SettingsStatusKind::RootUnsafe, false, true);
            }
            _ => self.complete_unresolved(plan.generation, plan.root_epoch),
        }
    }

    fn complete_candidate(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        document: SettingsDocument,
        baseline: SettingsFileBaseline,
    ) -> bool {
        self.runtime.with(|runtime| {
            runtime
                .active
                .as_mut()
                .and_then(|active| active.queue.as_mut())
                .is_some_and(|queue| {
                    queue.complete_reconciled_candidate(generation, root_epoch, document, baseline)
                        == SettingsCompletion::Saved
                })
        })
    }

    fn complete_reconciled_old(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
    ) {
        let follow = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            if queue.complete_reconciled_old(generation, root_epoch) != SettingsCompletion::Failed {
                return None;
            }
            Some((can_retry(queue, field), queue.next_plan()))
        });
        if let Some((retry, next)) = follow {
            self.mark_failed(field, retry);
            if let Some(plan) = next {
                self.start_plan(plan);
            }
        }
    }

    fn complete_unresolved(&self, generation: SettingsGeneration, root_epoch: SettingsRootEpoch) {
        let completed = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            Some(
                queue.complete_reconciled_unresolved(generation, root_epoch)
                    == SettingsCompletion::Uncertain,
            )
        }) == Some(true);
        if completed {
            self.stop_active();
            self.set_status(SettingsStatusKind::Uncertain, false);
            self.set_locale_status(SettingsStatusKind::Uncertain, false);
        }
    }
}
