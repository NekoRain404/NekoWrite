//! Tests split from worker.rs to keep the module under its line budget.
use super::*;

#[test]
fn failure_mapping_matches_the_frozen_table() {
    assert_eq!(
        snapshot_failure(TexProjectSnapshotRefusal::RootMissing),
        WorkerFailure::Message(MessageId::TexProjectRootMissing)
    );
    assert_eq!(
        snapshot_failure(TexProjectSnapshotRefusal::Unsafe),
        WorkerFailure::Message(MessageId::TexProjectUnsafe)
    );
    assert_eq!(
        snapshot_failure(TexProjectSnapshotRefusal::Cancelled),
        WorkerFailure::Cancelled
    );
    assert_eq!(
        main_failure(TexProjectMainRefusal::MainNotRegular),
        WorkerFailure::Message(MessageId::TexProjectMainUnsafe)
    );
    assert_eq!(
        main_failure(TexProjectMainRefusal::MainTooLarge),
        WorkerFailure::Message(MessageId::TexOpenTooLarge)
    );
    assert_eq!(
        config_failure(ProjectConfigError::TooLarge),
        MessageId::TexProjectConfigTooLarge
    );
    assert_eq!(
        config_failure(ProjectConfigError::UnsupportedSchema),
        MessageId::TexProjectConfigUnsupported
    );
    assert_eq!(
        config_failure(ProjectConfigError::ShellEscapeForbidden),
        MessageId::TexProjectConfigInvalid
    );
    assert_eq!(
        main_lookup_failure(ProjectMainError::Unsafe),
        MessageId::TexProjectMainUnsafe
    );
    assert_eq!(
        confirm_failure_message(&NoteError::SequenceExhausted),
        MessageId::TexOpenExhausted
    );
    assert_eq!(
        confirm_failure_message(&NoteError::PromptActive),
        MessageId::TexProjectStateChanged
    );
}

#[test]
fn member_failure_tables_cover_every_variant() {
    use MemberWorkerFailure as F;
    use TexProjectSnapshotRefusal as S;
    let snapshots = [
        (S::RootMissing, F::Missing),
        (S::RootNotDirectory, F::Missing),
        (S::UnsafePath, F::Unsafe),
        (S::Unsafe, F::Unsafe),
        (S::PermissionDenied, F::Permission),
        (S::Unsupported, F::Unsupported),
        (S::ConfigTooLarge, F::Failed),
        (S::Changed, F::Changed),
        (S::Unavailable, F::Failed),
        (S::Cancelled, F::Cancelled),
    ];
    for (input, expected) in snapshots {
        assert_eq!(member_snapshot_failure(input), expected, "{input:?}");
    }
    use TexProjectMainRefusal as M;
    let mains = [
        (M::RootChanged, F::Changed),
        (M::MainMissing, F::Missing),
        (M::MainNotRegular, F::Unsafe),
        (M::MainUnsafe, F::Unsafe),
        (M::MainTooLarge, F::TooLarge),
        (M::Changed, F::Changed),
        (M::PermissionDenied, F::Permission),
        (M::Unsupported, F::Unsupported),
        (M::Unavailable, F::Failed),
        (M::Cancelled, F::Cancelled),
    ];
    for (input, expected) in mains {
        assert_eq!(member_main_failure(input), expected, "{input:?}");
    }
    let sources = [
        (TexOpenError::InvalidUtf8 { valid_up_to: 0 }, F::InvalidText),
        (TexOpenError::NulUnsupported, F::InvalidText),
        (TexOpenError::SourceTooLarge, F::TooLarge),
        (TexOpenError::ViewTooLarge, F::TooLarge),
    ];
    for (input, expected) in sources {
        let label = format!("{input:?}");
        assert_eq!(member_source_failure(input), expected, "{label}");
    }
    assert_eq!(
        member_read_failure(TexReadFailure::Request(TexProjectRequestError::ZeroAttempt)),
        F::StateChanged
    );
    assert_eq!(
        member_read_failure(TexReadFailure::Request(
            TexProjectRequestError::InvalidMainPath
        )),
        F::Failed
    );
    assert_eq!(member_read_failure(TexReadFailure::Changed), F::Changed);
    assert_eq!(
        member_read_failure(TexReadFailure::TargetInvalid),
        F::Failed
    );
    assert_eq!(member_read_failure(TexReadFailure::Cancelled), F::Cancelled);
}

#[test]
fn truncated_lookup_missing_maps_to_changed() {
    use MemberWorkerFailure as F;
    assert_eq!(
        member_lookup_failure(true, ProjectMainError::Missing),
        F::Changed
    );
    assert_eq!(
        member_lookup_failure(false, ProjectMainError::Missing),
        F::Missing
    );
    assert_eq!(
        member_lookup_failure(true, ProjectMainError::Unsafe),
        F::Unsafe
    );
}
