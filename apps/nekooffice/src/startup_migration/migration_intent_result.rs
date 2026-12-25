//! Pure presentation state and frozen copy helpers for the pending migration
//! intent confirmation flow. No IO, port call or marker write lives here.

use nekooffice_localization::MessageId;
use nekooffice_migration::migration_intent::{
    AttemptId, MIGRATION_INTENT_CONFIRMATION_VERSION, MigrationIntentOutcome, MigrationIntentRecord,
};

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

pub(super) fn outcome_title_message_id(outcome: MigrationIntentOutcome) -> MessageId {
    match outcome {
        MigrationIntentOutcome::Recorded => MessageId::MigrationIntentOutcomeRecorded,
        MigrationIntentOutcome::ExistingMatching => {
            MessageId::MigrationIntentOutcomeAlreadyRecorded
        }
        MigrationIntentOutcome::Unconfirmed
        | MigrationIntentOutcome::UnconfirmedChanged
        | MigrationIntentOutcome::WorkerFailed
        | MigrationIntentOutcome::MalformedResult => MessageId::MigrationIntentOutcomeNotConfirmed,
        _ => MessageId::MigrationIntentOutcomeNotRecorded,
    }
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
    #[cfg(test)]
    mod title_mapping_tests {
        use super::*;
        use nekooffice_migration::migration_intent::MigrationIntentOutcome;

        const ALL_OUTCOMES: [MigrationIntentOutcome; 22] = [
            MigrationIntentOutcome::Recorded,
            MigrationIntentOutcome::ExistingMatching,
            MigrationIntentOutcome::ExistingDifferent,
            MigrationIntentOutcome::ExistingInvalid,
            MigrationIntentOutcome::NotPublishedCancelled,
            MigrationIntentOutcome::NotPublishedOther,
            MigrationIntentOutcome::SlotBaseMissing,
            MigrationIntentOutcome::SlotBaseNotDirectory,
            MigrationIntentOutcome::SlotUnsafePath,
            MigrationIntentOutcome::SlotNotRegular,
            MigrationIntentOutcome::SlotOversized,
            MigrationIntentOutcome::SlotPermissionDenied,
            MigrationIntentOutcome::SlotUnsupported,
            MigrationIntentOutcome::SlotUnavailable,
            MigrationIntentOutcome::Unconfirmed,
            MigrationIntentOutcome::UnconfirmedChanged,
            MigrationIntentOutcome::WorkerFailed,
            MigrationIntentOutcome::MalformedResult,
            MigrationIntentOutcome::Busy,
            MigrationIntentOutcome::Stale,
            MigrationIntentOutcome::TicketExhausted,
            MigrationIntentOutcome::EpochExhausted,
        ];

        fn check(outcomes: &[MigrationIntentOutcome], id: MessageId) {
            for outcome in outcomes {
                assert_eq!(outcome_title_message_id(*outcome), id, "{outcome:?}");
                assert!(!outcome.title().is_empty());
            }
        }

        #[test]
        fn every_outcome_maps_to_one_of_four_titles() {
            assert_eq!(ALL_OUTCOMES.len(), 22);
            for outcome in ALL_OUTCOMES {
                assert!(matches!(
                    outcome_title_message_id(outcome),
                    MessageId::MigrationIntentOutcomeRecorded
                        | MessageId::MigrationIntentOutcomeAlreadyRecorded
                        | MessageId::MigrationIntentOutcomeNotConfirmed
                        | MessageId::MigrationIntentOutcomeNotRecorded
                ));
            }
            check(
                &[MigrationIntentOutcome::Recorded],
                MessageId::MigrationIntentOutcomeRecorded,
            );
            check(
                &[MigrationIntentOutcome::ExistingMatching],
                MessageId::MigrationIntentOutcomeAlreadyRecorded,
            );
            check(
                &[
                    MigrationIntentOutcome::Unconfirmed,
                    MigrationIntentOutcome::UnconfirmedChanged,
                    MigrationIntentOutcome::WorkerFailed,
                    MigrationIntentOutcome::MalformedResult,
                ],
                MessageId::MigrationIntentOutcomeNotConfirmed,
            );
            check(
                &[
                    MigrationIntentOutcome::ExistingDifferent,
                    MigrationIntentOutcome::ExistingInvalid,
                    MigrationIntentOutcome::NotPublishedCancelled,
                    MigrationIntentOutcome::NotPublishedOther,
                    MigrationIntentOutcome::SlotBaseMissing,
                    MigrationIntentOutcome::SlotBaseNotDirectory,
                    MigrationIntentOutcome::SlotUnsafePath,
                    MigrationIntentOutcome::SlotNotRegular,
                    MigrationIntentOutcome::SlotOversized,
                    MigrationIntentOutcome::SlotPermissionDenied,
                    MigrationIntentOutcome::SlotUnsupported,
                    MigrationIntentOutcome::SlotUnavailable,
                    MigrationIntentOutcome::Busy,
                    MigrationIntentOutcome::Stale,
                    MigrationIntentOutcome::TicketExhausted,
                    MigrationIntentOutcome::EpochExhausted,
                ],
                MessageId::MigrationIntentOutcomeNotRecorded,
            );
        }
    }
}
