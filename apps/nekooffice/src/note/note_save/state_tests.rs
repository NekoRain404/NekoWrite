use super::super::replace_state::{
    BoundWorkerOutcome, bound_worker_feedback, preflight_outcome_error, replace_outcome_error,
    replace_request_error,
};
use super::*;
use nekooffice_docs::SaveOutcome;
use nekooffice_localization::{LanguageTag, Message, MessageId, builtin::builtin_catalogs};
use nekooffice_platform::ExistingFileCheckOutcome;
use nekooffice_platform::SelectedFileWriteOutcome as Outcome;
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplaceRequestError,
};

fn english(id: MessageId) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse("en").unwrap())
        .expect("resolve")
        .render(&Message::new(id))
        .expect("render")
}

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
        assert_eq!(
            feedback,
            SaveFeedback::Error(MessageId::NoteSaveStaleResult)
        );
        let text = english(MessageId::NoteSaveStaleResult);
        assert!(!text.contains("no file"));
        assert!(!text.contains("Saved"));
    }
}

#[test]
fn every_save_result_maps_to_the_frozen_feedback() {
    assert_eq!(
        save_worker_feedback(SaveResult::Clean, Some(Outcome::Created), false),
        SaveFeedback::Status(MessageId::NoteSaveSaved)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::StillDirty, Some(Outcome::Created), false),
        SaveFeedback::Status(MessageId::NoteSaveStillDirty)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Cancelled, Some(Outcome::Cancelled), false),
        SaveFeedback::Error(MessageId::NoteSaveCancelledPrePublish)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Failed, Some(Outcome::TargetExists), false),
        SaveFeedback::Error(MessageId::NoteCopyTargetExists)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Failed, None, false),
        SaveFeedback::Error(MessageId::NoteSaveNotPublished)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Unknown, Some(Outcome::Unconfirmed), false),
        SaveFeedback::Error(MessageId::NoteSaveUnknown)
    );
    assert_eq!(
        save_worker_feedback(SaveResult::Unknown, None, true),
        SaveFeedback::Error(MessageId::NoteSaveWorkerPanic)
    );
    assert!(!english(MessageId::NoteSaveUnknown).contains("no file"));
    assert!(!english(MessageId::NoteSaveWorkerPanic).contains("no file"));
}

#[test]
fn replace_outcomes_and_preflight_mapping_are_exact_and_never_claim_success() {
    for (outcome, expected, docs) in [
        (
            ExistingFileCheckOutcome::Changed,
            MessageId::NoteReplaceChanged,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Missing,
            MessageId::NoteReplaceMissing,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsafe,
            MessageId::NoteReplacePreflightUnsafe,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentMissing,
            MessageId::NoteReplaceParentMissing,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::ParentNotDirectory,
            MessageId::NoteReplaceParentNotDirectory,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::UnsafePath,
            MessageId::NoteReplaceUnsafePath,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::PermissionDenied,
            MessageId::NoteReplacePreflightPermission,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unsupported,
            MessageId::NoteReplacePreflightUnsupported,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Unavailable,
            MessageId::NoteReplacePreflightOsError,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Failed,
            MessageId::NoteReplacePreflightOsError,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileCheckOutcome::Cancelled,
            MessageId::NoteReplaceCancelled,
            SaveOutcome::Cancelled,
        ),
    ] {
        assert_eq!(preflight_outcome_error(outcome), expected);
        let worker = BoundWorkerOutcome::Preflight(outcome);
        assert_eq!(worker.docs_outcome(), docs);
        let text = english(expected);
        for forbidden in [
            "Saved",
            "saved to",
            "overwritten successfully",
            "Replaced",
            "Updated",
        ] {
            assert!(!text.contains(forbidden), "{outcome:?}: {text}");
        }
        assert_eq!(
            bound_worker_feedback(SaveResult::Failed, Some(&worker), false),
            SaveFeedback::Error(expected)
        );
    }

    let replace_cases = [
        (
            ExistingFileReplaceOutcome::Changed,
            MessageId::NoteReplaceChanged,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Missing,
            MessageId::NoteReplaceMissing,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unsafe,
            MessageId::NoteReplaceUnsafe,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafeMetadata,
            MessageId::NoteReplaceUnsafeMetadata,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafeParent,
            MessageId::NoteReplaceUnsafeParent,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::ParentMissing,
            MessageId::NoteReplaceParentMissing,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::ParentNotDirectory,
            MessageId::NoteReplaceParentNotDirectory,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::UnsafePath,
            MessageId::NoteReplaceUnsafePath,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::PermissionDenied,
            MessageId::NoteReplacePermission,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unsupported,
            MessageId::NoteReplaceUnsupported,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Unavailable,
            MessageId::NoteReplaceUnsupported,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::RecoveryFailed,
            MessageId::NoteReplaceRecoveryFailed,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::StageFailed,
            MessageId::NoteReplaceStageFailed,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Failed,
            MessageId::NoteReplaceFailed,
            SaveOutcome::Failed,
        ),
        (
            ExistingFileReplaceOutcome::Cancelled,
            MessageId::NoteReplaceCancelled,
            SaveOutcome::Cancelled,
        ),
    ];
    for (outcome, expected, docs) in replace_cases {
        assert_eq!(replace_outcome_error(&outcome), expected);
        let worker = BoundWorkerOutcome::Replace(outcome);
        assert_eq!(worker.docs_outcome(), docs);
        let text = english(expected);
        for forbidden in [
            "Saved",
            "saved to",
            "overwritten successfully",
            "Replaced",
            "Updated",
        ] {
            assert!(!text.contains(forbidden), "{text}");
        }
        assert_eq!(
            bound_worker_feedback(SaveResult::Failed, Some(&worker), false),
            SaveFeedback::Error(expected)
        );
    }

    assert_eq!(
        replace_request_error(ExistingFileReplaceRequestError::AttemptZero),
        MessageId::NoteSaveBoundStartFailed
    );
    assert_eq!(
        replace_request_error(ExistingFileReplaceRequestError::TooLarge),
        MessageId::NoteReplaceTooLarge
    );
    let too_large = english(MessageId::NoteReplaceTooLarge);
    assert!(!too_large.contains("no file was written"));
    assert!(too_large.contains("nothing was overwritten"));

    let unknown = BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Unknown);
    assert!(unknown.is_unknown());
    assert_eq!(unknown.docs_outcome(), SaveOutcome::Unknown);
    assert_eq!(
        bound_worker_feedback(SaveResult::Unknown, Some(&unknown), false),
        SaveFeedback::Error(MessageId::NoteReplaceUnknown)
    );
    assert!(!english(MessageId::NoteReplaceUnknown).contains("nothing was overwritten"));
    assert_eq!(
        bound_worker_feedback(SaveResult::Unknown, None, true),
        SaveFeedback::Error(MessageId::NoteReplaceWorkerPanic)
    );
    assert!(!english(MessageId::NoteReplaceWorkerPanic).contains("nothing was overwritten"));
    assert_eq!(
        bound_worker_feedback(SaveResult::Clean, None, false),
        SaveFeedback::Status(MessageId::NoteReplaceSaved)
    );
    assert_eq!(
        bound_worker_feedback(SaveResult::StillDirty, None, false),
        SaveFeedback::Status(MessageId::NoteSaveStillDirty)
    );
    assert_eq!(
        bound_worker_feedback(SaveResult::Stale, Some(&unknown), false),
        SaveFeedback::Error(MessageId::NoteReplaceStaleResult)
    );
}

#[test]
fn outcome_and_target_error_messages_are_exact() {
    for (outcome, expected) in [
        (Outcome::TargetExists, MessageId::NoteCopyTargetExists),
        (Outcome::TargetConflict, MessageId::NoteCopyTargetConflict),
        (Outcome::Failed, MessageId::NoteSaveNotPublished),
        (Outcome::ParentMissing, MessageId::NoteCopyParentMissing),
        (
            Outcome::ParentNotDirectory,
            MessageId::NoteCopyParentNotDirectory,
        ),
        (Outcome::UnsafePath, MessageId::NoteCopySymlink),
        (Outcome::PermissionDenied, MessageId::NoteCopyPermission),
        (Outcome::Unsupported, MessageId::NoteCopyUnsupported),
        (Outcome::Unavailable, MessageId::NoteSaveOsError),
    ] {
        assert_eq!(save_outcome_error(outcome), expected);
    }
    assert_eq!(
        save_target_error(SelectedFileTargetError::UnsupportedExtension),
        MessageId::NoteCopyExtension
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
        assert_eq!(save_target_error(error), MessageId::NoteCopyPathInvalid);
    }
    assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
}
