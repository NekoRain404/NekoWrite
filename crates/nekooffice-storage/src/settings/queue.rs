//! Pure single-writer settings queue. Per-field pending values are serialized
//! one field per plan; earliest sequence wins so no domain starves.

use std::collections::BTreeMap;

use super::queue_types::{
    SettingsConfirmed, SettingsField, SettingsQueueError, SettingsTransition, SettingsValue,
    SettingsWritePlan,
};
use super::{
    ColorSchemeChoice, SettingsDocument, SettingsGeneration, SettingsRootEpoch,
    SettingsWriteBaseline, SettingsWriteRequest,
};
use nekooffice_localization::LocalePreference;

mod complete;
mod plan;

#[derive(Clone, Debug)]
pub(super) struct PendingValue {
    value: SettingsValue,
    sequence: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ReconcileState {
    generation: SettingsGeneration,
    field: SettingsField,
}

#[derive(Debug)]
pub struct SettingsQueue {
    pub(super) root_epoch: SettingsRootEpoch,
    pub(super) next_generation: u64,
    pub(super) next_sequence: u64,
    pub(super) confirmed: SettingsConfirmed,
    pub(super) pending: BTreeMap<SettingsField, PendingValue>,
    pub(super) in_flight: Option<SettingsWritePlan>,
    pub(super) reconcile: Option<ReconcileState>,
    pub(super) failed: BTreeMap<SettingsField, SettingsGeneration>,
    pub(super) baseline_change: Option<(SettingsGeneration, SettingsField)>,
    pub(super) baseline_untrusted: bool,
    pub(super) uncertain: bool,
    pub(super) root_lost: bool,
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
            next_sequence: 0,
            confirmed,
            pending: BTreeMap::new(),
            in_flight: None,
            reconcile: None,
            failed: BTreeMap::new(),
            baseline_change: None,
            baseline_untrusted: false,
            uncertain: false,
            root_lost: false,
        }
    }

    pub fn confirmed(&self) -> &SettingsConfirmed {
        &self.confirmed
    }

    pub fn desired(&self) -> Option<ColorSchemeChoice> {
        match self.pending.get(&SettingsField::ColorScheme)?.value {
            SettingsValue::ColorScheme(choice) => Some(choice),
            SettingsValue::Locale(_) => None,
        }
    }

    pub fn desired_locale(&self) -> Option<LocalePreference> {
        match &self.pending.get(&SettingsField::Locale)?.value {
            SettingsValue::Locale(preference) => Some(preference.clone()),
            SettingsValue::ColorScheme(_) => None,
        }
    }

    pub fn pending_value(&self, field: SettingsField) -> Option<&SettingsValue> {
        self.pending.get(&field).map(|pending| &pending.value)
    }

    pub fn has_pending(&self) -> bool {
        self.pending
            .values()
            .any(|pending| !pending.value.matches(&self.confirmed.document))
    }

    pub fn in_flight_generation(&self) -> Option<SettingsGeneration> {
        self.in_flight.as_ref().map(|plan| plan.generation)
    }

    pub fn failed_generation(&self) -> Option<SettingsGeneration> {
        self.failed.get(&SettingsField::ColorScheme).copied()
    }

    pub fn failed_generation_for(&self, field: SettingsField) -> Option<SettingsGeneration> {
        self.failed.get(&field).copied()
    }

    pub fn failed_fields(&self) -> impl Iterator<Item = SettingsField> + '_ {
        self.failed.keys().copied()
    }

    pub fn is_reconciling(&self) -> bool {
        self.reconcile.is_some()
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

    pub(super) fn allocate_generation(&mut self) -> Result<SettingsGeneration, SettingsQueueError> {
        let next = self
            .next_generation
            .checked_add(1)
            .ok_or(SettingsQueueError::GenerationExhausted)?;
        let generation =
            SettingsGeneration::new(next).ok_or(SettingsQueueError::GenerationExhausted)?;
        self.next_generation = next;
        Ok(generation)
    }

    pub(super) fn allocate_sequence(&mut self) -> Result<u64, SettingsQueueError> {
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .ok_or(SettingsQueueError::GenerationExhausted)?;
        Ok(self.next_sequence)
    }

    pub(super) fn build_plan(
        &mut self,
        document: SettingsDocument,
        baseline: &SettingsWriteBaseline,
        value: SettingsValue,
        pending_sequence: u64,
    ) -> Result<SettingsWritePlan, SettingsQueueError> {
        let field = value.field();
        let candidate = value.apply(&document);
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
            field,
            pending_sequence,
        })
    }

    pub fn select(
        &mut self,
        choice: ColorSchemeChoice,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_value(SettingsValue::ColorScheme(choice))
    }

    pub fn select_locale(
        &mut self,
        preference: LocalePreference,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_value(SettingsValue::Locale(preference))
    }

    pub fn select_value(
        &mut self,
        value: SettingsValue,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        let field = value.field();
        if self.root_lost || self.uncertain {
            self.pending.remove(&field);
            return Err(SettingsQueueError::BaselineStale);
        }
        let sequence = self.allocate_sequence()?;
        if self.baseline_untrusted {
            // The selection supersedes this domain's prior failure even though
            // the shared baseline must be refreshed before any plan can start.
            self.pending.insert(field, PendingValue { value, sequence });
            self.failed.remove(&field);
            return Err(SettingsQueueError::BaselineStale);
        }
        let encoded = value.apply(&self.confirmed.document).encode();
        self.pending.insert(
            field,
            PendingValue {
                value: value.clone(),
                sequence,
            },
        );
        let _ = encoded.map_err(|_| SettingsQueueError::EncodeError)?;
        if self.in_flight.is_some() || self.reconcile.is_some() {
            // A newer accepted selection supersedes this domain's old failure
            // even while another domain owns the writer.
            self.failed.remove(&field);
            return Ok(SettingsTransition::Queued);
        }
        let previous_failure = self.failed.remove(&field);
        let scheduled = self.schedule_next();
        let outcome = match scheduled {
            Ok(Some(plan)) => Ok(SettingsTransition::Start(plan)),
            Ok(None) if self.earliest_writable() == Some(field) => {
                let pending = self
                    .pending
                    .get(&field)
                    .expect("current selection is pending")
                    .clone();
                let document = self.confirmed.document.clone();
                let baseline = self.confirmed.baseline.clone();
                self.build_plan(document, &baseline, pending.value, pending.sequence)
                    .map(|plan| {
                        self.in_flight = Some(plan.clone());
                        SettingsTransition::Start(plan)
                    })
            }
            Ok(None) => Ok(SettingsTransition::Queued),
            Err(error) => Err(error),
        };
        if outcome.is_err()
            && let Some(generation) = previous_failure
        {
            self.failed.insert(field, generation);
        }
        outcome
    }

    pub fn root_lost(&mut self) {
        self.root_lost = true;
        self.pending.clear();
        self.in_flight = None;
        self.reconcile = None;
        self.failed.clear();
        self.baseline_change = None;
        self.baseline_untrusted = true;
        self.uncertain = false;
    }

    pub fn suspend(&mut self) {
        self.pending.clear();
    }
}
