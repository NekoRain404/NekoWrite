use super::super::{
    SettingsDocument, SettingsGeneration, SettingsQueueError, SettingsRootEpoch,
    SettingsTransition, SettingsWriteBaseline, SettingsWritePlan,
};
use super::{PendingValue, SettingsField, SettingsQueue};

impl SettingsQueue {
    pub(super) fn earliest_writable(&self) -> Option<SettingsField> {
        self.pending
            .iter()
            .filter(|(field, _)| !self.failed.contains_key(field))
            .min_by_key(|(_, pending)| pending.sequence)
            .map(|(field, _)| *field)
    }

    pub fn next_plan(&mut self) -> Option<SettingsWritePlan> {
        self.schedule_next().ok().flatten()
    }

    /// Single idle scheduler shared by direct selection, write completion,
    /// failure follow-up and changed-baseline refresh. The earliest sequence
    /// among writable domains always wins; failed domains stay retryable until
    /// their own failure is cleared, without blocking other domains.
    pub(super) fn schedule_next(
        &mut self,
    ) -> Result<Option<SettingsWritePlan>, SettingsQueueError> {
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile.is_some()
        {
            return Ok(None);
        }
        let mut pending: Vec<(SettingsField, PendingValue)> = self
            .pending
            .iter()
            .map(|(field, value)| (*field, value.clone()))
            .collect();
        pending.sort_by_key(|(_, value)| value.sequence);
        for (field, pending) in pending {
            if self.failed.contains_key(&field) || pending.value.matches(&self.confirmed.document) {
                continue;
            }
            let document = self.confirmed.document.clone();
            let baseline = self.confirmed.baseline.clone();
            let plan = self.build_plan(document, &baseline, pending.value, pending.sequence)?;
            self.in_flight = Some(plan.clone());
            return Ok(Some(plan));
        }
        Ok(None)
    }

    pub fn retry_plan(&mut self) -> Option<SettingsWritePlan> {
        self.retry_plan_for(SettingsField::ColorScheme)
    }

    pub fn retry_plan_for(&mut self, field: SettingsField) -> Option<SettingsWritePlan> {
        self.failed.get(&field)?;
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile.is_some()
        {
            return None;
        }
        let pending = self.pending.get(&field)?.clone();
        if pending.value.matches(&self.confirmed.document) {
            self.failed.remove(&field);
            return None;
        }
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        let plan = self
            .build_plan(document, &baseline, pending.value, pending.sequence)
            .ok()?;
        self.failed.remove(&field);
        self.in_flight = Some(plan.clone());
        Some(plan)
    }

    pub fn can_retry_plan(&self) -> bool {
        self.can_retry_plan_for(SettingsField::ColorScheme)
    }

    pub fn can_retry_plan_for(&self, field: SettingsField) -> bool {
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile.is_some()
            || !self.failed.contains_key(&field)
        {
            return false;
        }
        let Some(pending) = self.pending.get(&field) else {
            return false;
        };
        if pending.value.matches(&self.confirmed.document) {
            return false;
        }
        pending
            .value
            .apply(&self.confirmed.document)
            .encode()
            .is_ok()
            && self
                .next_generation
                .checked_add(1)
                .and_then(SettingsGeneration::new)
                .is_some()
    }

    pub fn refresh_after_changed(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        confirmed_document: SettingsDocument,
        baseline: SettingsWriteBaseline,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        if self.root_lost || root_epoch != self.root_epoch {
            return Err(SettingsQueueError::StaleGeneration);
        }
        let field = self
            .baseline_change
            .and_then(|(changed_generation, field)| {
                (changed_generation == generation).then_some(field)
            })
            .or_else(|| {
                self.failed
                    .iter()
                    .find_map(|(field, failed)| (*failed == generation).then_some(*field))
            })
            .ok_or(SettingsQueueError::StaleGeneration)?;
        self.confirmed = super::SettingsConfirmed::new(confirmed_document, baseline);
        if self.failed.get(&field) == Some(&generation) {
            self.failed.remove(&field);
        }
        self.baseline_change = None;
        self.baseline_untrusted = false;
        Ok(match self.schedule_next()? {
            Some(plan) => SettingsTransition::Start(plan),
            None => SettingsTransition::Queued,
        })
    }
}
