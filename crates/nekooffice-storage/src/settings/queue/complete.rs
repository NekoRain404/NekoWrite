use super::super::queue_types::{SettingsCompletion, SettingsField, SettingsWritePlan};
use super::super::{
    SettingsDocument, SettingsFileBaseline, SettingsGeneration, SettingsRootEpoch,
    SettingsWriteBaseline,
};
use super::{ReconcileState, SettingsQueue};

impl SettingsQueue {
    pub fn complete_saved(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        document: SettingsDocument,
        baseline: SettingsFileBaseline,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self
                .in_flight
                .as_ref()
                .is_none_or(|plan| plan.generation != generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        let fields = self
            .in_flight
            .as_ref()
            .map(|plan| plan.fields.clone())
            .unwrap_or_default();
        self.in_flight = None;
        for field in fields {
            self.failed.remove(&field);
        }
        self.reconcile = None;
        self.baseline_untrusted = false;
        self.uncertain = false;
        self.confirmed = super::super::SettingsConfirmed::new(
            document,
            SettingsWriteBaseline::Existing(baseline),
        );
        SettingsCompletion::Saved
    }

    pub fn complete_refused(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self
                .in_flight
                .as_ref()
                .is_none_or(|plan| plan.generation != generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        let plan = self.in_flight.take().expect("checked above");
        for field in plan.fields {
            self.failed.insert(field, generation);
        }
        self.baseline_untrusted = false;
        SettingsCompletion::Failed
    }

    pub fn complete_baseline_changed(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self
                .in_flight
                .as_ref()
                .is_none_or(|plan| plan.generation != generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        let plan = self.in_flight.take().expect("checked above");
        for field in &plan.fields {
            self.failed.insert(*field, generation);
        }
        self.baseline_change = Some((generation, plan.fields.to_vec()));
        self.baseline_untrusted = true;
        SettingsCompletion::Failed
    }

    pub fn begin_unknown_reconcile(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> bool {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self
                .in_flight
                .as_ref()
                .is_none_or(|plan| plan.generation != generation)
        {
            return false;
        }
        let plan = self.in_flight.take().expect("checked above");
        self.reconcile = Some(ReconcileState {
            generation,
            fields: plan.fields.to_vec(),
        });
        true
    }

    pub fn complete_reconciled_candidate(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        document: SettingsDocument,
        baseline: SettingsFileBaseline,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self.reconcile.as_ref().map(|state| state.generation) != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        let reconcile = self.reconcile.take().expect("checked above");
        for field in reconcile.fields {
            self.failed.remove(&field);
        }
        self.baseline_untrusted = false;
        self.uncertain = false;
        self.confirmed = super::super::SettingsConfirmed::new(
            document,
            SettingsWriteBaseline::Existing(baseline),
        );
        SettingsCompletion::Saved
    }

    pub fn complete_reconciled_old(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self.reconcile.as_ref().map(|state| state.generation) != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        let reconcile = self.reconcile.take().expect("checked above");
        for field in reconcile.fields {
            self.failed.insert(field, generation);
        }
        self.baseline_untrusted = false;
        SettingsCompletion::Failed
    }

    pub fn complete_reconciled_unresolved(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self.reconcile.as_ref().map(|state| state.generation) != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        self.reconcile = None;
        self.baseline_untrusted = true;
        self.uncertain = true;
        SettingsCompletion::Uncertain
    }

    pub fn pending_for(&self, field: SettingsField) -> Option<&super::SettingsValue> {
        self.pending.get(&field).map(|pending| &pending.value)
    }

    pub fn plan_field(plan: &SettingsWritePlan) -> SettingsField {
        plan.field
    }
}
