//! Unknown-write reconciliation, split from write completion to keep both
//! orchestration files below the review threshold.

use super::*;

impl SettingsUi {
    pub(super) fn finish_unknown(&self, plan: SettingsWritePlan) {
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
        self.set_font_status(SettingsStatusKind::Uncertain, false);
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
            self.set_font_status(SettingsStatusKind::Uncertain, false);
        }
    }
}
