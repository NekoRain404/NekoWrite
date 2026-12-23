//! Pure presentation state and frozen copy helpers for the pending migration
//! intent confirmation flow. No IO, port call or marker write lives here.

use nekooffice_migration::migration_intent::{
    AttemptId, MIGRATION_INTENT_CONFIRMATION_VERSION, MigrationIntentOutcome, MigrationIntentRecord,
};

pub(super) const ACTION_TEXT: &str = "Record migration intent…";
pub(super) const CONFIRM_TITLE_TEXT: &str = "Record migration intent";
pub(super) const CONFIRM_NOTE_TEXT: &str = "This creates only a pending migration intent marker. No data is copied and no folder is verified, selected, or migrated.";
pub(super) const SOURCE_LABEL_TEXT: &str = "Legacy folder (unverified)";
pub(super) const TARGET_LABEL_TEXT: &str = "Proposed location (absent)";
pub(super) const MARKER_LABEL_TEXT: &str =
    "Pending migration intent marker (absent; to be created)";
pub(super) const IMPACT_TEXT: &str = "Only the pending migration intent marker will be created. No migration data is copied; no folder is verified, selected, or changed; no settings, documents, or services are opened.";
pub(super) const RUNNING_TITLE_TEXT: &str = "Recording migration intent";
pub(super) const RUNNING_MESSAGE_TEXT: &str = "Creating the pending migration intent marker…";
pub(super) const RUNNING_CANCEL_MESSAGE_TEXT: &str =
    "Cancellation requested; waiting for the intent operation to stop…";
pub(super) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the write already in progress is not interrupted and its late result is discarded.";

/// Escaped display strings bound into the confirmation surface; raw paths live
/// only in the re-validated binding and encoded record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ConfirmView {
    pub(super) source_display: String,
    pub(super) target_display: String,
    pub(super) marker_display: String,
    pub(super) confirmation_version: String,
}

impl ConfirmView {
    pub(super) fn new(
        source_display: String,
        target_display: String,
        marker_display: String,
    ) -> Self {
        Self {
            source_display,
            target_display,
            marker_display,
            confirmation_version: MIGRATION_INTENT_CONFIRMATION_VERSION.to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MigrationIntentView {
    Idle,
    Confirm(ConfirmView),
    Running,
    Outcome(MigrationIntentOutcome),
}

/// The attempt id is derived from the same monotonic ticket counter as the UI
/// ticket; no clock or randomness is consulted.
pub(super) fn attempt_id_for_ticket(ticket: u64) -> AttemptId {
    AttemptId(format!("nko129-migration-intent-{ticket}"))
}

/// Re-verify the confirmation version bound into the confirmation surface
/// against the current constant and the canonical encoded record before any
/// write starts. Mismatches fail closed with zero port calls.
pub(super) fn confirmation_gate(confirm_version: &str, record_bytes: &[u8]) -> bool {
    if confirm_version != MIGRATION_INTENT_CONFIRMATION_VERSION {
        return false;
    }
    MigrationIntentRecord::decode(record_bytes).is_ok_and(|record| {
        record.confirmation_version() == MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_migration::migration_intent::MigrationIntentBinding;
    use nekooffice_migration::preflight::MIGRATION_MARKER_ID;
    use nekooffice_migration::{
        CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
        StartupEnvironment, plan_from_environment,
    };

    fn sample_record() -> Vec<u8> {
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some("/tmp/nko-intent-unit".into()),
            home: None,
        });
        let preflight = nekooffice_migration::preflight::Preflight::from_plan(&plan)
            .expect("valid preflight fixture");
        let outcomes = vec![
            CandidateOutcome {
                id: NEKOFFICE_CANDIDATE_ID,
                status: CandidateStatus::Absent,
            },
            CandidateOutcome {
                id: LEGACY_CANDIDATE_ID,
                status: CandidateStatus::PresentUnverified,
            },
            CandidateOutcome {
                id: MIGRATION_MARKER_ID,
                status: CandidateStatus::Absent,
            },
        ];
        MigrationIntentBinding::from_checked_legacy(&preflight, &outcomes, 1, 2)
            .expect("valid binding")
            .record_bytes()
    }

    #[test]
    fn confirmation_gate_accepts_the_frozen_version_and_rejects_mismatches() {
        let record = sample_record();
        assert!(confirmation_gate(
            MIGRATION_INTENT_CONFIRMATION_VERSION,
            &record
        ));
        assert!(!confirmation_gate("other-confirmation-version", &record));
        assert!(!confirmation_gate(
            MIGRATION_INTENT_CONFIRMATION_VERSION,
            b"garbage"
        ));
        let mut tampered = record.clone();
        let decoded = MigrationIntentRecord::decode(&record).expect("canonical record");
        tampered.truncate(tampered.len() - 1);
        assert_eq!(
            decoded.confirmation_version(),
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
        );
        assert!(!confirmation_gate(
            MIGRATION_INTENT_CONFIRMATION_VERSION,
            &tampered
        ));
    }

    #[test]
    fn attempt_ids_derive_deterministically_from_the_ticket_counter() {
        assert_eq!(
            attempt_id_for_ticket(1),
            AttemptId("nko129-migration-intent-1".to_owned())
        );
        assert_eq!(
            attempt_id_for_ticket(u64::MAX),
            AttemptId(format!("nko129-migration-intent-{}", u64::MAX))
        );
    }
}
