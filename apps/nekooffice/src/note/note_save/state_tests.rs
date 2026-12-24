use super::*;
use nekooffice_platform::SelectedFileWriteOutcome as Outcome;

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
fn bound_outcomes_and_stale_mapping_are_exact_and_never_claim_success() {
    for (outcome, expected, docs) in [
        (
            ExistingFileCheckOutcome::MatchesBaseline,
            BOUND_SAVE_UNSAFE_REPLACE,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Changed,
            BOUND_SAVE_CHANGED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Missing,
            BOUND_SAVE_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsafe,
            BOUND_SAVE_UNSAFE,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentMissing,
            BOUND_SAVE_PARENT_MISSING,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentNotDirectory,
            BOUND_SAVE_PARENT_NOT_DIRECTORY,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::UnsafePath,
            BOUND_SAVE_UNSAFE_PATH,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::PermissionDenied,
            BOUND_SAVE_PERMISSION,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsupported,
            BOUND_SAVE_UNSUPPORTED,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unavailable,
            BOUND_SAVE_OS_ERROR,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Failed,
            BOUND_SAVE_OS_ERROR,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Cancelled,
            BOUND_SAVE_CANCELLED,
            SaveOutcome::Cancelled,
        ),
    ] {
        assert_eq!(bound_outcome_error(outcome), expected);
        assert_eq!(bound_docs_outcome(outcome), docs);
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
            bound_worker_feedback(SaveResult::Failed, Some(outcome), false),
            SaveFeedback::Error(expected)
        );
    }
    for result in [
        SaveResult::Clean,
        SaveResult::StillDirty,
        SaveResult::Failed,
        SaveResult::Cancelled,
        SaveResult::Unknown,
    ] {
        assert_eq!(
            bound_worker_feedback(
                result,
                Some(ExistingFileCheckOutcome::MatchesBaseline),
                false
            ),
            SaveFeedback::Error(BOUND_SAVE_UNSAFE_REPLACE)
        );
    }
    assert_eq!(
        bound_worker_feedback(
            SaveResult::Stale,
            Some(ExistingFileCheckOutcome::Cancelled),
            false
        ),
        SaveFeedback::Error(BOUND_SAVE_STALE_RESULT)
    );
    assert_eq!(
        bound_worker_feedback(SaveResult::Failed, None, true),
        SaveFeedback::Error(BOUND_SAVE_WORKER_PANIC)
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
