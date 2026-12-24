use nekooffice_storage::trash::*;

#[test]
fn recovery_table_never_deletes_an_unchanged_source() {
    assert_eq!(
        decide(RecoveryCase::Captured),
        RecoveryDecision::RemoveUncommittedEntry
    );
    assert_eq!(
        decide(RecoveryCase::RetireIntent {
            source: Presence::Matches,
            quarantine: Presence::Absent
        }),
        RecoveryDecision::AbortRetire
    );
    assert_eq!(
        decide(RecoveryCase::RetireIntent {
            source: Presence::Absent,
            quarantine: Presence::Absent
        }),
        RecoveryDecision::MarkRetired
    );
    assert_eq!(
        decide(RecoveryCase::RetireIntent {
            source: Presence::Different,
            quarantine: Presence::Absent
        }),
        RecoveryDecision::NeedsAttention(
            "The source or quarantine copy changed while it was being moved."
        )
    );
    assert_eq!(
        decide(RecoveryCase::RestorePublishing {
            target: Presence::Absent,
            temp: Presence::Matches
        }),
        RecoveryDecision::DeleteEmptyTempAndDirs
    );
    assert_eq!(
        decide(RecoveryCase::DeleteIntent),
        RecoveryDecision::FinishDelete
    );
}
