//! Pure contracts, guarded worker and result mapping for bound TeX overwrite.

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_localization::MessageId;
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
    ExistingFileReplaceRequestError,
};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileTarget,
};

use super::tex_save::TexSaveFeedback;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TexBoundWorkerOutcome {
    Preflight(ExistingFileCheckOutcome),
    ReplaceRequest(ExistingFileReplaceRequestError),
    Replace(ExistingFileReplaceOutcome),
}

impl TexBoundWorkerOutcome {
    pub(crate) fn docs_outcome(&self) -> SaveOutcome {
        match self {
            Self::Preflight(ExistingFileCheckOutcome::Cancelled)
            | Self::Replace(ExistingFileReplaceOutcome::Cancelled) => SaveOutcome::Cancelled,
            Self::Preflight(ExistingFileCheckOutcome::MatchesBaseline) => SaveOutcome::Failed,
            Self::Preflight(_) | Self::ReplaceRequest(_) => SaveOutcome::Failed,
            Self::Replace(ExistingFileReplaceOutcome::Unknown) => SaveOutcome::Unknown,
            Self::Replace(ExistingFileReplaceOutcome::Replaced { .. }) => SaveOutcome::Saved,
            Self::Replace(_) => SaveOutcome::Failed,
        }
    }

    pub(crate) fn is_unknown(&self) -> bool {
        matches!(self, Self::Replace(ExistingFileReplaceOutcome::Unknown))
    }

    pub(crate) fn new_baseline(&self) -> Option<&CreatedFileBaseline> {
        match self {
            Self::Replace(ExistingFileReplaceOutcome::Replaced { baseline }) => Some(baseline),
            _ => None,
        }
    }

    pub(crate) fn is_replaced(&self) -> bool {
        matches!(
            self,
            Self::Replace(ExistingFileReplaceOutcome::Replaced { .. })
        )
    }
}

/// Read-only baseline preflight must match before the replacement adapter is
/// called; cancellation after preflight also avoids starting replacement.
pub(super) fn run_tex_bound_worker(
    preflight: &dyn ExistingFileCheckPort,
    check_request: &ExistingFileCheckRequest,
    replace: &dyn ExistingFileReplacePort,
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
    bytes: Vec<u8>,
    cancel: &CancelFlag,
) -> TexBoundWorkerOutcome {
    let checked = preflight.check_existing(check_request, cancel);
    if checked != ExistingFileCheckOutcome::MatchesBaseline {
        return TexBoundWorkerOutcome::Preflight(checked);
    }
    if cancel.is_cancelled() {
        return TexBoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Cancelled);
    }
    let request =
        match ExistingFileReplaceRequest::new(target, baseline, bytes, check_request.attempt()) {
            Ok(request) => request,
            Err(error) => return TexBoundWorkerOutcome::ReplaceRequest(error),
        };
    // No history capture lives on this path; Unknown is returned without retry.
    TexBoundWorkerOutcome::Replace(replace.replace_existing(&request, cancel))
}

fn tex_bound_failure_message(outcome: Option<&TexBoundWorkerOutcome>) -> MessageId {
    match outcome {
        None => MessageId::TexSaveReplaceFailed,
        Some(TexBoundWorkerOutcome::Preflight(outcome)) => match outcome {
            ExistingFileCheckOutcome::Changed => MessageId::TexSaveChanged,
            ExistingFileCheckOutcome::Missing | ExistingFileCheckOutcome::ParentMissing => {
                MessageId::TexSaveMissing
            }
            ExistingFileCheckOutcome::Unsafe
            | ExistingFileCheckOutcome::UnsafePath
            | ExistingFileCheckOutcome::ParentNotDirectory => MessageId::TexSaveUnsafe,
            ExistingFileCheckOutcome::PermissionDenied => MessageId::TexSavePermission,
            ExistingFileCheckOutcome::Unsupported
            | ExistingFileCheckOutcome::Unavailable
            | ExistingFileCheckOutcome::Failed
            | ExistingFileCheckOutcome::MatchesBaseline => MessageId::TexSaveReplaceFailed,
            ExistingFileCheckOutcome::Cancelled => MessageId::TexSaveReplaceCancelled,
        },
        Some(TexBoundWorkerOutcome::ReplaceRequest(error)) => match error {
            ExistingFileReplaceRequestError::AttemptZero => MessageId::TexSaveReplaceNotStarted,
            ExistingFileReplaceRequestError::TooLarge => MessageId::TexSaveTooLarge,
        },
        Some(TexBoundWorkerOutcome::Replace(outcome)) => match outcome {
            ExistingFileReplaceOutcome::Replaced { .. } => MessageId::TexSaveReplaceFailed,
            ExistingFileReplaceOutcome::Changed => MessageId::TexSaveChanged,
            ExistingFileReplaceOutcome::Missing | ExistingFileReplaceOutcome::ParentMissing => {
                MessageId::TexSaveMissing
            }
            ExistingFileReplaceOutcome::Unsafe
            | ExistingFileReplaceOutcome::UnsafeMetadata
            | ExistingFileReplaceOutcome::UnsafeParent
            | ExistingFileReplaceOutcome::UnsafePath
            | ExistingFileReplaceOutcome::ParentNotDirectory => MessageId::TexSaveUnsafe,
            ExistingFileReplaceOutcome::PermissionDenied => MessageId::TexSavePermission,
            ExistingFileReplaceOutcome::Unsupported
            | ExistingFileReplaceOutcome::Unavailable
            | ExistingFileReplaceOutcome::RecoveryFailed
            | ExistingFileReplaceOutcome::StageFailed
            | ExistingFileReplaceOutcome::Failed => MessageId::TexSaveReplaceFailed,
            ExistingFileReplaceOutcome::Cancelled => MessageId::TexSaveReplaceCancelled,
            ExistingFileReplaceOutcome::Unknown => MessageId::TexSaveReplaceUnknown,
        },
    }
}

pub(crate) fn tex_bound_feedback(
    result: SaveResult,
    outcome: Option<&TexBoundWorkerOutcome>,
    panicked: bool,
) -> TexSaveFeedback {
    if panicked {
        return TexSaveFeedback::Error(MessageId::TexSaveReplaceUnknown);
    }
    match result {
        SaveResult::Clean => TexSaveFeedback::Status(MessageId::TexSaveReplaced),
        SaveResult::StillDirty => TexSaveFeedback::Status(MessageId::TexSaveStillDirty),
        SaveResult::Cancelled => TexSaveFeedback::Error(MessageId::TexSaveReplaceCancelled),
        SaveResult::Unknown => TexSaveFeedback::Error(MessageId::TexSaveReplaceUnknown),
        SaveResult::Stale => {
            TexSaveFeedback::Error(if outcome.is_some_and(TexBoundWorkerOutcome::is_replaced) {
                MessageId::TexSaveReplacedStale
            } else {
                MessageId::TexSaveReplaceStale
            })
        }
        SaveResult::Failed => TexSaveFeedback::Error(tex_bound_failure_message(outcome)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_docs::SaveResult as S;
    use nekooffice_localization::MessageId as M;
    use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome as R;
    use nekooffice_platform::{
        CancelFlag, ExistingFileCheckOutcome as C, LinuxSelectedFilePort, SelectedFilePort,
        SelectedFileTarget, SelectedFileWriteRequest,
    };
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    type O = TexBoundWorkerOutcome;
    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn baseline() -> CreatedFileBaseline {
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target")
            })
            .join("nko-tex-bound-unit");
        std::fs::create_dir_all(&base).expect("baseline dir");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("mode");
        let path = base.join(format!(
            "baseline-{}-{}.tex",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
        let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1).expect("request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let baseline = creation.created_baseline().cloned().expect("baseline");
        let _ = std::fs::remove_file(path);
        baseline
    }

    fn fb(result: S, outcome: Option<O>, panicked: bool) -> M {
        tex_bound_feedback(result, outcome.as_ref(), panicked).message()
    }

    #[test]
    fn preflight_replace_and_request_failures_map_exactly() {
        let checks = [
            (C::Changed, M::TexSaveChanged),
            (C::Missing, M::TexSaveMissing),
            (C::ParentMissing, M::TexSaveMissing),
            (C::Unsafe, M::TexSaveUnsafe),
            (C::UnsafePath, M::TexSaveUnsafe),
            (C::ParentNotDirectory, M::TexSaveUnsafe),
            (C::PermissionDenied, M::TexSavePermission),
            (C::Unsupported, M::TexSaveReplaceFailed),
            (C::Unavailable, M::TexSaveReplaceFailed),
            (C::Failed, M::TexSaveReplaceFailed),
            (C::Cancelled, M::TexSaveReplaceCancelled),
            (C::MatchesBaseline, M::TexSaveReplaceFailed),
        ];
        for (outcome, expected) in checks {
            assert_eq!(
                fb(S::Failed, Some(O::Preflight(outcome)), false),
                expected,
                "{outcome:?}"
            );
        }
        let replaces = [
            (R::Changed, M::TexSaveChanged),
            (R::Missing, M::TexSaveMissing),
            (R::ParentMissing, M::TexSaveMissing),
            (R::Unsafe, M::TexSaveUnsafe),
            (R::UnsafeMetadata, M::TexSaveUnsafe),
            (R::UnsafeParent, M::TexSaveUnsafe),
            (R::UnsafePath, M::TexSaveUnsafe),
            (R::ParentNotDirectory, M::TexSaveUnsafe),
            (R::PermissionDenied, M::TexSavePermission),
            (R::Unsupported, M::TexSaveReplaceFailed),
            (R::Unavailable, M::TexSaveReplaceFailed),
            (R::RecoveryFailed, M::TexSaveReplaceFailed),
            (R::StageFailed, M::TexSaveReplaceFailed),
            (R::Failed, M::TexSaveReplaceFailed),
            (R::Cancelled, M::TexSaveReplaceCancelled),
            (R::Unknown, M::TexSaveReplaceUnknown),
        ];
        for (outcome, expected) in replaces {
            assert_eq!(fb(S::Failed, Some(O::Replace(outcome)), false), expected);
        }
        for (outcome, expected) in [
            (
                ExistingFileReplaceRequestError::AttemptZero,
                M::TexSaveReplaceNotStarted,
            ),
            (
                ExistingFileReplaceRequestError::TooLarge,
                M::TexSaveTooLarge,
            ),
        ] {
            assert_eq!(
                fb(S::Failed, Some(O::ReplaceRequest(outcome)), false),
                expected
            );
        }
    }

    #[test]
    fn success_stale_unknown_and_panic_never_claim_unconfirmed_success() {
        let replaced = || {
            O::Replace(R::Replaced {
                baseline: baseline(),
            })
        };
        assert_eq!(fb(S::Clean, Some(replaced()), false), M::TexSaveReplaced);
        assert_eq!(
            fb(S::StillDirty, Some(replaced()), false),
            M::TexSaveStillDirty
        );
        assert_eq!(
            fb(S::Stale, Some(replaced()), false),
            M::TexSaveReplacedStale
        );
        assert_eq!(fb(S::Stale, None, false), M::TexSaveReplaceStale);
        assert_eq!(fb(S::Unknown, None, false), M::TexSaveReplaceUnknown);
        assert_eq!(fb(S::Failed, None, true), M::TexSaveReplaceUnknown);
    }

    #[test]
    fn worker_outcome_methods_are_total() {
        let unknown = O::Replace(R::Unknown);
        assert_eq!(unknown.docs_outcome(), SaveOutcome::Unknown);
        assert!(unknown.is_unknown());
        assert!(unknown.new_baseline().is_none());
        let replaced = O::Replace(R::Replaced {
            baseline: baseline(),
        });
        assert_eq!(replaced.docs_outcome(), SaveOutcome::Saved);
        assert!(replaced.new_baseline().is_some());
        assert!(replaced.is_replaced());
        let cancelled = O::Preflight(C::Cancelled);
        assert_eq!(cancelled.docs_outcome(), SaveOutcome::Cancelled);
        let matched = O::Preflight(C::MatchesBaseline);
        assert_eq!(matched.docs_outcome(), SaveOutcome::Failed);
    }
}
