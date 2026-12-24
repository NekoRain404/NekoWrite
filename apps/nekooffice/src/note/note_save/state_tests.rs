use super::super::replace_state::{
    BoundWorkerOutcome, PREFLIGHT_OS_ERROR_TEXT, PREFLIGHT_PERMISSION_TEXT, PREFLIGHT_UNSAFE_TEXT,
    PREFLIGHT_UNSUPPORTED_TEXT, REPLACE_SAVE_CANCELLED, REPLACE_SAVE_CHANGED, REPLACE_SAVE_FAILED,
    REPLACE_SAVE_MISSING, REPLACE_SAVE_PARENT_MISSING, REPLACE_SAVE_PARENT_NOT_DIRECTORY,
    REPLACE_SAVE_PERMISSION, REPLACE_SAVE_RECOVERY_FAILED, REPLACE_SAVE_STAGE_FAILED,
    REPLACE_SAVE_STALE_RESULT, REPLACE_SAVE_TOO_LARGE, REPLACE_SAVE_UNAVAILABLE,
    REPLACE_SAVE_UNKNOWN, REPLACE_SAVE_UNSAFE, REPLACE_SAVE_UNSAFE_METADATA,
    REPLACE_SAVE_UNSAFE_PARENT, REPLACE_SAVE_UNSAFE_PATH, REPLACE_SAVE_UNSUPPORTED,
    REPLACE_SAVE_WORKER_PANIC, REPLACE_SAVED_STATUS, REPLACE_STILL_DIRTY_STATUS,
    bound_worker_feedback, preflight_outcome_error, replace_outcome_error, replace_request_error,
};
use super::*;
use nekooffice_docs::SaveOutcome;
use nekooffice_platform::ExistingFileCheckOutcome;
use nekooffice_platform::SelectedFileWriteOutcome as Outcome;
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplaceRequestError,
};

#[test]
fn dialog_and_target_id_shapes_are_frozen() {
    for (kind, name) in [
        (NoteKind::Md, "Untitled.md"),
        (NoteKind::Mdx, "Untitled.mdx"),
    ] {
        let dialog = save_file_dialog(kind);
        assert_eq!(dialog.title.as_deref(), Some("Save"));
        assert_eq!(dialog.button_label.as_deref(), Some("Save"));
        assert_eq!(dialog.file_name.as_deref(), Some(name));
        assert_eq!(dialog.filters.len(), 1);
        assert_eq!(dialog.filters[0].name, "Markdown");
        assert_eq!(dialog.filters[0].extensions, vec!["md", "mdx"]);
    }
    assert_eq!(first_save_target_id(7), SaveTargetId::new("first-save:7"));
    let target = SelectedFileTarget::new("/tmp/a.Md").expect("valid");
    assert!(save_extension_matches(NoteKind::Md, &target));
    assert!(!save_extension_matches(NoteKind::Mdx, &target));
}

#[test]
fn stale_failure_is_fail_closed_and_never_a_success_claim() {
    for outcome in [Some(Outcome::Created), Some(Outcome::Unconfirmed), None] {
        let feedback = save_worker_feedback(SaveResult::Stale, outcome, outcome.is_none());
        assert_eq!(feedback, SaveFeedback::Error(SAVE_STALE_RESULT_TEXT));
        assert!(!SAVE_STALE_RESULT_TEXT.contains("no file"));
        assert!(!SAVE_STALE_RESULT_TEXT.contains("Saved"));
    }
}

#[test]
fn every_save_result_maps_to_the_frozen_feedback() {
    assert_eq!(
        save_worker_feedback(SaveResult::Clean, Some(Outcome::Created), false),
        SaveFeedback::Status(SAVED_STATUS)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::StillDirty, Some(Outcome::Created), false),
        SaveFeedback::Status(STILL_DIRTY_STATUS)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Cancelled, Some(Outcome::Cancelled), false),
        SaveFeedback::Error(SAVE_CANCELLED_PREPUBLISH_TEXT)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Failed, Some(Outcome::TargetExists), false),
        SaveFeedback::Error(SAVE_TARGET_EXISTS_TEXT)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Failed, None, false),
        SaveFeedback::Error(SAVE_NOT_PUBLISHED_TEXT)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Unknown, Some(Outcome::Unconfirmed), false),
        SaveFeedback::Error(SAVE_UNKNOWN_TEXT)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Unknown, None, true),
        SaveFeedback::Error(SAVE_WORKER_PANIC_TEXT)
    );
    assert!(!SAVE_UNKNOWN_TEXT.contains("no file"));
    assert!(!SAVE_WORKER_PANIC_TEXT.contains("no file"));
}

#[test]
fn replace_outcomes_and_preflight_mapping_are_exact_and_never_claim_success() {
    for (outcome, expected, docs) in [
        (
            ExistingFileCheckOutcome::Changed,
            REPLACE_SAVE_CHANGED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Missing,
            REPLACE_SAVE_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsafe,
            PREFLIGHT_UNSAFE_TEXT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentMissing,
            REPLACE_SAVE_PARENT_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentNotDirectory,
            REPLACE_SAVE_PARENT_NOT_DIRECTORY,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::UnsafePath,
            REPLACE_SAVE_UNSAFE_PATH,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::PermissionDenied,
            PREFLIGHT_PERMISSION_TEXT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsupported,
            PREFLIGHT_UNSUPPORTED_TEXT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unavailable,
            PREFLIGHT_OS_ERROR_TEXT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Failed,
            PREFLIGHT_OS_ERROR_TEXT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Cancelled,
            REPLACE_SAVE_CANCELLED,
            SaveOutcome::Cancelled,
        ),
    ] {
        assert_eq!(preflight_outcome_error(outcome), expected);
        let worker = BoundWorkerOutcome::Preflight(outcome);
        assert_eq!(worker.docs_outcome(), docs);
        for forbidden in [
            "Saved",
            "saved to",
            "overwritten successfully",
            "Replaced",
            "Updated",
        ] {
            assert!(!expected.contains(forbidden), "{outcome:?}: {expected}");
        }
        assert_eq!(
            bound_worker_feedback(SaveResult::Failed, Some(&worker), false),
            SaveFeedback::Error(expected)
        );
    }

    let replace_cases = [
        (
            ExistingFileReplaceOutcome::Changed,
            REPLACE_SAVE_CHANGED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Missing,
            REPLACE_SAVE_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unsafe,
            REPLACE_SAVE_UNSAFE,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafeMetadata,
            REPLACE_SAVE_UNSAFE_METADATA,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafeParent,
            REPLACE_SAVE_UNSAFE_PARENT,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::ParentMissing,
            REPLACE_SAVE_PARENT_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::ParentNotDirectory,
            REPLACE_SAVE_PARENT_NOT_DIRECTORY,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafePath,
            REPLACE_SAVE_UNSAFE_PATH,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::PermissionDenied,
            REPLACE_SAVE_PERMISSION,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unsupported,
            REPLACE_SAVE_UNSUPPORTED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unavailable,
            REPLACE_SAVE_UNAVAILABLE,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::RecoveryFailed,
            REPLACE_SAVE_RECOVERY_FAILED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::StageFailed,
            REPLACE_SAVE_STAGE_FAILED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Failed,
            REPLACE_SAVE_FAILED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Cancelled,
            REPLACE_SAVE_CANCELLED,
            SaveOutcome::Cancelled,
        ),
    ];
    for (outcome, expected, docs) in replace_cases {
        assert_eq!(replace_outcome_error(&outcome), expected);
        let worker = BoundWorkerOutcome::Replace(outcome);
        assert_eq!(worker.docs_outcome(), docs);
        for forbidden in [
            "Saved",
            "saved to",
            "overwritten successfully",
            "Replaced",
            "Updated",
        ] {
            assert!(!expected.contains(forbidden), "{expected}");
        }
        assert_eq!(
            bound_worker_feedback(SaveResult::Failed, Some(&worker), false),
            SaveFeedback::Error(expected)
        );
    }

    assert_eq!(
        replace_request_error(ExistingFileReplaceRequestError::AttemptZero),
        BOUND_SAVE_START_FAILED
    );
    assert_eq!(
        replace_request_error(ExistingFileReplaceRequestError::TooLarge),
        REPLACE_SAVE_TOO_LARGE
    );
    assert!(!REPLACE_SAVE_TOO_LARGE.contains("no file was written"));
    assert!(REPLACE_SAVE_TOO_LARGE.contains("nothing was overwritten"));

    let unknown = BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Unknown);
    assert!(unknown.is_unknown());
    assert_eq!(unknown.docs_outcome(), SaveOutcome::Unknown);
    assert_eq!(
        bound_worker_feedback(SaveResult::Unknown, Some(&unknown), false),
        SaveFeedback::Error(REPLACE_SAVE_UNKNOWN)
    );
    assert!(!REPLACE_SAVE_UNKNOWN.contains("nothing was overwritten"));
    assert_eq!(
        bound_worker_feedback(SaveResult::Unknown, None, true),
        SaveFeedback::Error(REPLACE_SAVE_WORKER_PANIC)
    );
    assert!(!REPLACE_SAVE_WORKER_PANIC.contains("nothing was overwritten"));
    assert_eq!(
        bound_worker_feedback(SaveResult::Clean, None, false),
        SaveFeedback::Status(REPLACE_SAVED_STATUS)
    );
    assert_eq!(
        bound_worker_feedback(SaveResult::StillDirty, None, false),
        SaveFeedback::Status(REPLACE_STILL_DIRTY_STATUS)
    );
    assert_eq!(
        bound_worker_feedback(SaveResult::Stale, Some(&unknown), false),
        SaveFeedback::Error(REPLACE_SAVE_STALE_RESULT)
    );
}

#[test]
fn outcome_and_target_error_messages_are_exact() {
    for (outcome, expected) in [
        (Outcome::TargetExists, SAVE_TARGET_EXISTS_TEXT),
        (Outcome::TargetConflict, SAVE_TARGET_CONFLICT_TEXT),
        (Outcome::Failed, SAVE_NOT_PUBLISHED_TEXT),
        (Outcome::ParentMissing, SAVE_PARENT_MISSING_TEXT),
        (Outcome::ParentNotDirectory, SAVE_PARENT_NOT_DIRECTORY_TEXT),
        (Outcome::UnsafePath, SAVE_SYMLINK_TEXT),
        (Outcome::PermissionDenied, SAVE_PERMISSION_TEXT),
        (Outcome::Unsupported, SAVE_UNSUPPORTED_TEXT),
        (Outcome::Unavailable, SAVE_OS_ERROR_TEXT),
    ] {
        assert_eq!(save_outcome_error(outcome), expected);
    }
    assert_eq!(
        save_target_error(SelectedFileTargetError::UnsupportedExtension),
        SAVE_EXTENSION_TEXT
    );
    for error in [
        SelectedFileTargetError::Empty,
        SelectedFileTargetError::NulByte,
        SelectedFileTargetError::Relative,
        SelectedFileTargetError::RootPath,
        SelectedFileTargetError::TrailingSeparator,
        SelectedFileTargetError::EmptySegment,
        SelectedFileTargetError::CurrentDirectory,
        SelectedFileTargetError::ParentDirectory,
        SelectedFileTargetError::LeafTooLong,
        SelectedFileTargetError::InvalidLeafEncoding,
    ] {
        assert_eq!(save_target_error(error), SAVE_PATH_INVALID_TEXT);
    }
    assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
}
