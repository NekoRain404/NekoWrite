//! Single idle scheduler and group retry planning.

use super::super::{
    SettingsDocument, SettingsGeneration, SettingsQueueError, SettingsRootEpoch,
    SettingsTransition, SettingsWriteBaseline, SettingsWritePlan,
};
use super::{PendingValue, SettingsField, SettingsQueue};

impl SettingsQueue {
    pub fn next_plan(&mut self) -> Option<SettingsWritePlan> {
        self.schedule_next().ok().flatten()
    }

    /// Earliest pending write group wins. Appearance subfields within the
    /// winning group are overlaid together on the newest confirmed document.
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
        let mut groups_seen: Vec<SettingsField> = Vec::new();
        for (field, _) in pending {
            let group_seed = field.group()[0];
            if groups_seen.contains(&group_seed) {
                continue;
            }
            groups_seen.push(group_seed);
            let entries = self.pending_group(field, false);
            if entries.is_empty() {
                continue;
            }
            let document = self.confirmed.document.clone();
            let baseline = self.confirmed.baseline.clone();
            let plan = self.build_group_plan(document, &baseline, &entries)?;
            self.in_flight = Some(plan.clone());
            return Ok(Some(plan));
        }
        Ok(None)
    }

    pub fn retry_plan(&mut self) -> Option<SettingsWritePlan> {
        self.retry_plan_for(SettingsField::ColorScheme)
    }

    /// Retry the whole write group containing `field`, including other
    /// pending subfields in that group. Locale retry never includes appearance.
    pub fn retry_plan_for(&mut self, field: SettingsField) -> Option<SettingsWritePlan> {
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile.is_some()
            || !field
                .group()
                .iter()
                .any(|item| self.failed.contains_key(item))
        {
            return None;
        }
        let entries = self.pending_group(field, true);
        if entries.is_empty() {
            for item in field.group() {
                self.failed.remove(item);
            }
            return None;
        }
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        let plan = self.build_group_plan(document, &baseline, &entries).ok()?;
        for item in field.group() {
            self.failed.remove(item);
        }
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
            || !field
                .group()
                .iter()
                .any(|item| self.failed.contains_key(item))
        {
            return false;
        }
        let entries = self.pending_group(field, true);
        if entries.is_empty() {
            return false;
        }
        let mut candidate = self.confirmed.document.clone();
        for (_, pending) in entries {
            candidate = pending.value.apply(&candidate);
        }
        candidate.encode().is_ok()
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
        let changed = self
            .baseline_change
            .as_ref()
            .and_then(|(changed_generation, fields)| {
                (*changed_generation == generation).then(|| fields.clone())
            });
        let failed_matching: Vec<SettingsField> = self
            .failed
            .iter()
            .filter_map(|(field, failed)| (*failed == generation).then_some(*field))
            .collect();
        if changed.is_none() && failed_matching.is_empty() {
            return Err(SettingsQueueError::StaleGeneration);
        }
        let affected = changed.unwrap_or(failed_matching);
        // A value already satisfied by the old confirmed document is not an
        // unsaved local intent and must not shadow a later external change.
        self.prune_satisfied_pending();
        self.confirmed = super::super::SettingsConfirmed::new(confirmed_document, baseline);
        self.prune_satisfied_pending();
        for field in &affected {
            if self.failed.get(field) == Some(&generation) {
                self.failed.remove(field);
            }
        }
        self.baseline_change = None;
        self.baseline_untrusted = false;
        Ok(match self.schedule_next()? {
            Some(plan) => SettingsTransition::Start(plan),
            None => SettingsTransition::Queued,
        })
    }
}
