//! Appearance subfield grouping and merge helpers. Theme and color may share
//! one plan; locale remains a separate group so it never blocks or rewrites
//! appearance values.

use super::queue::PendingValue;
use super::queue_types::SettingsField;
use super::{SettingsGeneration, SettingsQueue, SettingsQueueError, SettingsTransition};

impl SettingsQueue {
    pub(super) fn group_failed(&self, seed: SettingsField) -> bool {
        seed.group()
            .iter()
            .any(|field| self.failed.contains_key(field))
    }

    pub(super) fn take_group_failures(
        &mut self,
        seed: SettingsField,
    ) -> Vec<(SettingsField, SettingsGeneration)> {
        seed.group()
            .iter()
            .filter_map(|field| {
                self.failed
                    .remove(field)
                    .map(|generation| (*field, generation))
            })
            .collect()
    }

    pub(super) fn restore_group_failures(
        &mut self,
        failures: Vec<(SettingsField, SettingsGeneration)>,
    ) {
        for (field, generation) in failures {
            self.failed.insert(field, generation);
        }
    }

    /// Pending entries of one write group, ordered by selection sequence.
    /// Failure is group-wide: while any subfield is failed, normal scheduling
    /// reports no entries rather than emitting a half-set appearance plan.
    pub(super) fn pending_group(
        &self,
        seed: SettingsField,
        include_failed: bool,
    ) -> Vec<(SettingsField, PendingValue)> {
        if !include_failed && self.group_failed(seed) {
            return Vec::new();
        }
        let mut entries: Vec<_> = seed
            .group()
            .iter()
            .copied()
            .filter_map(|field| {
                let pending = self.pending.get(&field)?.clone();
                (!pending.value.matches(&self.confirmed.document)).then_some((field, pending))
            })
            .collect();
        entries.sort_by_key(|(_, pending)| pending.sequence);
        entries
    }

    /// Existing single-field selections retain the 106 behavior of issuing a
    /// no-op write when the latest value already equals confirmed. Appearance
    /// batch selection never reaches this fallback with no pending values.
    pub(super) fn force_single_plan(
        &mut self,
        field: SettingsField,
    ) -> Result<SettingsTransition, SettingsQueueError> {
        let Some(pending) = self.pending.get(&field).cloned() else {
            return Ok(SettingsTransition::Queued);
        };
        let document = self.confirmed.document.clone();
        let baseline = self.confirmed.baseline.clone();
        let plan = self.build_group_plan(document, &baseline, &[(field, pending)])?;
        self.in_flight = Some(plan.clone());
        Ok(SettingsTransition::Start(plan))
    }

    pub(super) fn validate_pending_group(
        &self,
        seed: SettingsField,
    ) -> Result<(), SettingsQueueError> {
        let entries = self.pending_group(seed, false);
        let mut candidate = self.confirmed.document.clone();
        for (_, pending) in entries {
            candidate = pending.value.apply(&candidate);
        }
        candidate
            .encode()
            .map(|_| ())
            .map_err(|_| SettingsQueueError::EncodeError)
    }
}
