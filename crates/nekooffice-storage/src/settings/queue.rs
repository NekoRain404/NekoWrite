//! Pure single-writer settings queue. Appearance subfields and locale are
//! pending independently; an appearance plan overlays both appearance
//! subfields, while locale never shares an appearance write.

use std::collections::BTreeMap;

use nekooffice_localization::LocalePreference;

use super::queue_types::{
    SettingsConfirmed, SettingsField, SettingsQueueError, SettingsTransition, SettingsValue,
    SettingsWritePlan,
};
use super::{
    AppearancePreference, ColorSchemeChoice, SettingsDocument, SettingsGeneration,
    SettingsRootEpoch, SettingsWriteBaseline, SettingsWriteRequest, ThemeId,
};

mod complete;
mod plan;

#[derive(Clone, Debug)]
pub(super) struct PendingValue {
    pub(super) value: SettingsValue,
    pub(super) sequence: u64,
}

#[derive(Clone, Debug)]
pub(super) struct ReconcileState {
    pub(super) generation: SettingsGeneration,
    pub(super) fields: Vec<SettingsField>,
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
    pub(super) baseline_change: Option<(SettingsGeneration, Vec<SettingsField>)>,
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
            _ => None,
        }
    }

    pub fn desired_theme_id(&self) -> Option<ThemeId> {
        match self.pending.get(&SettingsField::ThemeId)?.value {
            SettingsValue::ThemeId(ref theme) => Some(theme.clone()),
            _ => None,
        }
    }

    pub fn desired_locale(&self) -> Option<LocalePreference> {
        match &self.pending.get(&SettingsField::Locale)?.value {
            SettingsValue::Locale(preference) => Some(preference.clone()),
            _ => None,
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

    pub fn failed_generation_any(&self, field: SettingsField) -> Option<SettingsGeneration> {
        field
            .group()
            .iter()
            .find_map(|item| self.failed.get(item).copied())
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

    /// Build one official write plan from the newest confirmed document by
    /// overlaying the selected pending subfields in their selection order.
    pub(super) fn build_group_plan(
        &mut self,
        document: SettingsDocument,
        baseline: &SettingsWriteBaseline,
        entries: &[(SettingsField, PendingValue)],
    ) -> Result<SettingsWritePlan, SettingsQueueError> {
        let first = entries.first().ok_or(SettingsQueueError::EncodeError)?;
        let mut candidate = document;
        let mut fields = Vec::with_capacity(entries.len());
        for (_, pending) in entries {
            candidate = pending.value.apply(&candidate);
            fields.push(pending.value.field());
        }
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
            field: first.0,
            fields: fields.into_boxed_slice(),
            pending_sequence: first.1.sequence,
        })
    }

    pub fn select(
        &mut self,
        choice: ColorSchemeChoice,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_values(vec![SettingsValue::ColorScheme(choice)])
    }

    pub fn select_theme_id(
        &mut self,
        theme_id: ThemeId,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_values(vec![SettingsValue::ThemeId(theme_id)])
    }

    /// Select both appearance subfields as one logical preference. Only
    /// subfields that differ from the current desired value become pending.
    pub fn select_appearance(
        &mut self,
        preference: AppearancePreference,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        let document = &self.confirmed.document;
        let theme = self
            .pending
            .get(&SettingsField::ThemeId)
            .and_then(|pending| match &pending.value {
                SettingsValue::ThemeId(theme) => Some(theme.clone()),
                _ => None,
            })
            .unwrap_or_else(|| document.theme_id());
        let color = self
            .pending
            .get(&SettingsField::ColorScheme)
            .and_then(|pending| match pending.value {
                SettingsValue::ColorScheme(choice) => Some(choice),
                _ => None,
            })
            .unwrap_or_else(|| document.color_scheme());
        let mut values = Vec::new();
        if theme != preference.theme_id {
            values.push(SettingsValue::ThemeId(preference.theme_id));
        }
        if color != preference.color_scheme {
            values.push(SettingsValue::ColorScheme(preference.color_scheme));
        }
        if values.is_empty() {
            if !self.group_failed(SettingsField::ThemeId) {
                return Ok(SettingsTransition::Queued);
            }
            if self.root_lost || self.uncertain || self.baseline_untrusted {
                return Err(SettingsQueueError::BaselineStale);
            }
            let previous = self.take_group_failures(SettingsField::ThemeId);
            if self.in_flight.is_some() || self.reconcile.is_some() {
                return Ok(SettingsTransition::Queued);
            }
            let outcome = match self.schedule_next() {
                Ok(Some(plan)) => Ok(SettingsTransition::Start(plan)),
                Ok(None) => Ok(SettingsTransition::Queued),
                Err(error) => Err(error),
            };
            if outcome.is_err() {
                self.restore_group_failures(previous);
            }
            return outcome;
        }
        self.select_values(values)
    }

    pub fn select_font_field(
        &mut self,
        field: nekooffice_fonts::FontField,
        value: nekooffice_fonts::FontFieldValue,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        let value = SettingsValue::font(field, value)?;
        self.select_values(vec![value])
    }

    /// Apply one validated multi-field font repair/selection as a single
    /// font-group plan. Callers build each update through FontFieldUpdate::new.
    pub fn select_font_updates(
        &mut self,
        updates: Vec<nekooffice_fonts::FontFieldUpdate>,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        if updates.is_empty() {
            return Ok(SettingsTransition::Queued);
        }
        self.select_values(updates.into_iter().map(SettingsValue::Font).collect())
    }

    pub fn select_locale(
        &mut self,
        preference: LocalePreference,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_values(vec![SettingsValue::Locale(preference)])
    }

    pub fn select_value(
        &mut self,
        value: SettingsValue,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        self.select_values(vec![value])
    }

    fn select_values(
        &mut self,
        values: Vec<SettingsValue>,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        if self.root_lost || self.uncertain {
            for value in &values {
                self.pending.remove(&value.field());
            }
            return Err(SettingsQueueError::BaselineStale);
        }
        let mut sequences = Vec::with_capacity(values.len());
        for _ in &values {
            sequences.push(self.allocate_sequence()?);
        }
        let mut fields = Vec::with_capacity(values.len());
        let mut previous_failures = Vec::new();
        let mut failure_taken = false;
        for (value, sequence) in values.into_iter().zip(sequences) {
            let field = value.field();
            fields.push(field);
            if !failure_taken {
                // Starting a new attempt for one appearance subfield also
                // retries every unsaved subfield, so the write stays whole.
                previous_failures = self.take_group_failures(field);
                failure_taken = true;
            }
            self.pending.insert(field, PendingValue { value, sequence });
        }
        if self.baseline_untrusted {
            return Err(SettingsQueueError::BaselineStale);
        }
        if let Err(error) = self.validate_pending_group(fields[0]) {
            self.restore_group_failures(previous_failures);
            return Err(error);
        }
        if self.in_flight.is_some() || self.reconcile.is_some() {
            return Ok(SettingsTransition::Queued);
        }
        let outcome = match self.schedule_next() {
            Ok(Some(plan)) => Ok(SettingsTransition::Start(plan)),
            Ok(None) if fields.len() == 1 && !self.failed.contains_key(&fields[0]) => {
                self.force_single_plan(fields[0])
            }
            Ok(None) => Ok(SettingsTransition::Queued),
            Err(error) => Err(error),
        };
        if outcome.is_err() {
            self.restore_group_failures(previous_failures);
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

    /// A pending value matched by a newly confirmed document no longer
    /// represents an unsaved local intent; keeping it would let an old value
    /// override a later external change.
    pub(super) fn prune_satisfied_pending(&mut self) {
        let document = &self.confirmed.document;
        self.pending
            .retain(|_, pending| !pending.value.matches(document));
    }

    pub fn suspend(&mut self) {
        self.pending.clear();
    }
}
