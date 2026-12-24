//! Pure single-writer settings queue: monotonic generations, latest-pending
//! coalescing, confirmed-document merging and fail-closed unknown/root-loss
//! state. No filesystem IO or platform clock lives here.

use super::queue_types::{
    SettingsCompletion, SettingsConfirmed, SettingsQueueError, SettingsTransition,
    SettingsWritePlan,
};
use super::{
    ColorSchemeChoice, SettingsDocument, SettingsFileBaseline, SettingsGeneration,
    SettingsRootEpoch, SettingsWriteBaseline, SettingsWriteRequest,
};

#[derive(Debug)]
pub struct SettingsQueue {
    root_epoch: SettingsRootEpoch,
    next_generation: u64,
    confirmed: SettingsConfirmed,
    desired: Option<ColorSchemeChoice>,
    in_flight: Option<SettingsWritePlan>,
    reconcile_generation: Option<SettingsGeneration>,
    failed_generation: Option<SettingsGeneration>,
    baseline_untrusted: bool,
    uncertain: bool,
    root_lost: bool,
}

impl SettingsQueue {
    pub fn new(root_epoch: SettingsRootEpoch, confirmed: SettingsConfirmed) -> Self {
        Self::with_generation_seed(root_epoch, confirmed, 0)
    }

    /// Test/lifecycle seam: `last_used` is the last allocated generation.
    pub fn with_generation_seed(
        root_epoch: SettingsRootEpoch,
        confirmed: SettingsConfirmed,
        last_used: u64,
    ) -> Self {
        Self {
            root_epoch,
            next_generation: last_used,
            confirmed,
            desired: None,
            in_flight: None,
            reconcile_generation: None,
            failed_generation: None,
            baseline_untrusted: false,
            uncertain: false,
            root_lost: false,
        }
    }
    pub fn confirmed(&self) -> &SettingsConfirmed {
        &self.confirmed
    }
    pub fn desired(&self) -> Option<ColorSchemeChoice> {
        self.desired
    }
    pub fn in_flight_generation(&self) -> Option<SettingsGeneration> {
        self.in_flight.as_ref().map(|plan| plan.generation)
    }
    pub fn failed_generation(&self) -> Option<SettingsGeneration> {
        self.failed_generation
    }
    pub fn is_reconciling(&self) -> bool {
        self.reconcile_generation.is_some()
    }
    pub fn is_uncertain(&self) -> bool {
        self.uncertain
    }
    pub fn is_root_lost(&self) -> bool {
        self.root_lost
    }
    pub fn is_baseline_untrusted(&self) -> bool {
        self.baseline_untrusted
    }

    fn allocate_generation(&mut self) -> Result<SettingsGeneration, SettingsQueueError> {
        let next = self
            .next_generation
            .checked_add(1)
            .ok_or(SettingsQueueError::GenerationExhausted)?;
        let generation =
            SettingsGeneration::new(next).ok_or(SettingsQueueError::GenerationExhausted)?;
        self.next_generation = next;
        Ok(generation)
    }

    fn build_plan(
        &mut self,
        document: SettingsDocument,
        baseline: &SettingsWriteBaseline,
        choice: ColorSchemeChoice,
    ) -> Result<SettingsWritePlan, SettingsQueueError> {
        let candidate = document.with_color_scheme(choice);
        let bytes = candidate
            .encode()
            .map_err(|_| SettingsQueueError::EncodeError)?;
        let generation = self.allocate_generation()?;
        let request = SettingsWriteRequest {
            root_epoch: self.root_epoch,
            baseline: baseline.clone(),
            bytes,
        };
        Ok(SettingsWritePlan {
            generation,
            root_epoch: self.root_epoch,
            document: candidate,
            request,
        })
    }
    pub fn select(
        &mut self,
        choice: ColorSchemeChoice,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        if self.root_lost || self.uncertain {
            self.desired = None;
            return Err(SettingsQueueError::BaselineStale);
        }
        if self.baseline_untrusted {
            self.desired = Some(choice);
            return Err(SettingsQueueError::BaselineStale);
        }
        if self.in_flight.is_some() || self.reconcile_generation.is_some() {
            let encoded = self.confirmed.document.with_color_scheme(choice).encode();
            // The newest user choice is pending even when its candidate cannot
            // be encoded; an older pending must never become the next write.
            self.desired = Some(choice);
            encoded.map_err(|_| SettingsQueueError::EncodeError)?;
            return Ok(SettingsTransition::Queued);
        }
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        // Record the newest choice before planning can fail so an older pending
        // cannot be retried after EncodeError or GenerationExhausted.
        self.desired = Some(choice);
        let plan = self.build_plan(document, &baseline, choice)?;
        self.failed_generation = None;
        self.in_flight = Some(plan.clone());
        Ok(SettingsTransition::Start(plan))
    }
    pub fn next_plan(&mut self) -> Option<SettingsWritePlan> {
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile_generation.is_some()
            || self.failed_generation.is_some()
        {
            return None;
        }
        let choice = self.desired?;
        if choice == self.confirmed.document.color_scheme() {
            return None;
        }
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        let plan = self.build_plan(document, &baseline, choice).ok()?;
        self.in_flight = Some(plan.clone());
        Some(plan)
    }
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
        self.in_flight = None;
        self.failed_generation = None;
        self.reconcile_generation = None;
        self.baseline_untrusted = false;
        self.uncertain = false;
        self.confirmed =
            SettingsConfirmed::new(document, SettingsWriteBaseline::Existing(baseline));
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
        self.in_flight = None;
        self.failed_generation = Some(generation);
        self.baseline_untrusted = false;
        SettingsCompletion::Failed
    }

    /// Baseline was reported changed by the platform; select/retry must first
    /// refresh it through a read-only re-read.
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
        self.in_flight = None;
        self.failed_generation = Some(generation);
        self.baseline_untrusted = true;
        SettingsCompletion::Failed
    }
    pub fn retry_plan(&mut self) -> Option<SettingsWritePlan> {
        let _failed = self.failed_generation?;
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile_generation.is_some()
        {
            return None;
        }
        let choice = self.desired?;
        if choice == self.confirmed.document.color_scheme() {
            self.failed_generation = None;
            return None;
        }
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        let plan = self.build_plan(document, &baseline, choice).ok()?;
        self.failed_generation = None;
        self.in_flight = Some(plan.clone());
        Some(plan)
    }
    pub fn can_retry_plan(&self) -> bool {
        if self.root_lost
            || self.uncertain
            || self.baseline_untrusted
            || self.in_flight.is_some()
            || self.reconcile_generation.is_some()
            || self.failed_generation.is_none()
        {
            return false;
        }
        let Some(choice) = self.desired else {
            return false;
        };
        if choice == self.confirmed.document.color_scheme() {
            return false;
        }
        self.confirmed
            .document
            .with_color_scheme(choice)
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
        if self.root_lost
            || root_epoch != self.root_epoch
            || self.failed_generation != Some(generation)
        {
            return Err(SettingsQueueError::StaleGeneration);
        }
        let desired = self.desired;
        // Persist the read-only refresh before planning: a latest pending that
        // cannot be encoded must not leave the queue stuck on the old baseline.
        self.confirmed = SettingsConfirmed::new(confirmed_document, baseline.clone());
        self.failed_generation = None;
        self.baseline_untrusted = false;
        let Some(choice) = desired else {
            return Ok(SettingsTransition::Queued);
        };
        let document = self.confirmed.document.clone();
        if choice == document.color_scheme() {
            return Ok(SettingsTransition::Queued);
        }
        let plan = self.build_plan(document, &baseline, choice)?;
        self.in_flight = Some(plan.clone());
        Ok(SettingsTransition::Start(plan))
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
        self.in_flight = None;
        self.reconcile_generation = Some(generation);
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
            || self.reconcile_generation != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        self.reconcile_generation = None;
        self.failed_generation = None;
        self.baseline_untrusted = false;
        self.uncertain = false;
        self.confirmed =
            SettingsConfirmed::new(document, SettingsWriteBaseline::Existing(baseline));
        SettingsCompletion::Saved
    }
    pub fn complete_reconciled_old(
        &mut self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
    ) -> SettingsCompletion {
        if self.root_lost
            || root_epoch != self.root_epoch
            || self.reconcile_generation != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        self.reconcile_generation = None;
        self.failed_generation = Some(generation);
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
            || self.reconcile_generation != Some(generation)
        {
            return SettingsCompletion::IgnoredStale;
        }
        self.reconcile_generation = None;
        self.baseline_untrusted = true;
        self.uncertain = true;
        SettingsCompletion::Uncertain
    }
    pub fn root_lost(&mut self) {
        self.root_lost = true;
        self.desired = None;
        self.in_flight = None;
        self.reconcile_generation = None;
        self.failed_generation = None;
        self.baseline_untrusted = true;
        self.uncertain = false;
    }
    pub fn suspend(&mut self) {
        self.desired = None;
    }
}
