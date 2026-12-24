//! Frozen errno to finite outcome mappings for guarded replacement.
//!
//! Every branch is fail-closed: only the exact errno values named by the
//! replacement card get a specific outcome; anything else falls to the
//! phase's conservative fallback.

use nekooffice_storage::existing_file_replace::ExistingFileReplaceOutcome as Outcome;
use rustix::io::Errno;

use super::temp::TempKind;

pub(super) fn parent_open_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::ParentMissing,
        Errno::NOTDIR => Outcome::ParentNotDirectory,
        Errno::LOOP => Outcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Unavailable,
    }
}

pub(super) fn parent_fstat_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => Outcome::Failed,
    }
}

pub(super) fn fstatfs_error(error: Errno) -> Outcome {
    match error {
        // ENOTSUP and EOPNOTSUPP share one Linux errno value.
        Errno::NOSYS | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Unavailable,
    }
}

pub(super) fn allowed_fs_type(fs_type: u64) -> bool {
    matches!(fs_type, 0xEF53 | 0x5846_5342 | 0x9123_683E | 0xF2F5_2010)
}

pub(super) fn parent_xattr_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Failed,
    }
}

pub(super) fn leaf_stat_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::Missing,
        Errno::LOOP => Outcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => Outcome::Failed,
    }
}

pub(super) fn leaf_open_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::Missing,
        Errno::LOOP => Outcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => Outcome::Failed,
    }
}

pub(super) fn target_fstat_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => Outcome::Failed,
    }
}

pub(super) fn xattr_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Failed,
    }
}

pub(super) fn old_copy_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP | Errno::INVAL => Outcome::Unsupported,
        _ => Outcome::RecoveryFailed,
    }
}

pub(super) fn candidate_create_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP | Errno::INVAL => Outcome::Unsupported,
        _ => Outcome::StageFailed,
    }
}

pub(super) fn temp_fchmod_error(kind: TempKind, error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP | Errno::INVAL => Outcome::Unsupported,
        _ => match kind {
            TempKind::Old => Outcome::RecoveryFailed,
            TempKind::New => Outcome::StageFailed,
        },
    }
}

pub(super) fn temp_fstat_error(kind: TempKind, error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => match kind {
            TempKind::Old => Outcome::RecoveryFailed,
            TempKind::New => Outcome::StageFailed,
        },
    }
}

pub(super) fn candidate_metadata_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::OPNOTSUPP | Errno::INVAL => Outcome::Unsupported,
        _ => Outcome::UnsafeMetadata,
    }
}

pub(super) fn rename_not_published_error(error: Errno) -> Outcome {
    match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::XDEV | Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::StageFailed,
    }
}

#[cfg(test)]
pub(super) fn temp_fsync_error(_error: Errno) -> Outcome {
    Outcome::StageFailed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_errno_mappings_match_the_card() {
        for (error, expected) in [
            (Errno::NOENT, Outcome::ParentMissing),
            (Errno::NOTDIR, Outcome::ParentNotDirectory),
            (Errno::LOOP, Outcome::UnsafePath),
            (Errno::ACCESS, Outcome::PermissionDenied),
            (Errno::PERM, Outcome::PermissionDenied),
            (Errno::NOSYS, Outcome::Unsupported),
            (Errno::INVAL, Outcome::Unsupported),
            (Errno::OPNOTSUPP, Outcome::Unsupported),
            (Errno::IO, Outcome::Unavailable),
        ] {
            assert_eq!(parent_open_error(error), expected, "parent {error:?}");
        }
        for (error, expected) in [
            (Errno::ACCESS, Outcome::PermissionDenied),
            (Errno::IO, Outcome::Failed),
        ] {
            assert_eq!(parent_fstat_error(error), expected);
            assert_eq!(target_fstat_error(error), expected);
        }
        assert_eq!(fstatfs_error(Errno::NOSYS), Outcome::Unsupported);
        assert_eq!(fstatfs_error(Errno::OPNOTSUPP), Outcome::Unsupported);
        assert_eq!(fstatfs_error(Errno::IO), Outcome::Unavailable);
        for allowed in [0xEF53, 0x5846_5342, 0x9123_683E, 0xF2F5_2010] {
            assert!(allowed_fs_type(allowed));
        }
        for denied in [0x0102_1994, 0x794C_7630, 0xEF53 + 1] {
            assert!(!allowed_fs_type(denied));
        }
        for (error, expected) in [
            (Errno::ACCESS, Outcome::PermissionDenied),
            (Errno::NOSYS, Outcome::Unsupported),
            (Errno::OPNOTSUPP, Outcome::Unsupported),
            (Errno::IO, Outcome::Failed),
        ] {
            assert_eq!(parent_xattr_error(error), expected);
            assert_eq!(xattr_error(error), expected);
        }
        for error in [Errno::ACCESS, Errno::PERM] {
            assert_eq!(leaf_stat_error(error), Outcome::PermissionDenied);
            assert_eq!(leaf_open_error(error), Outcome::PermissionDenied);
        }
        assert_eq!(leaf_stat_error(Errno::NOENT), Outcome::Missing);
        assert_eq!(leaf_stat_error(Errno::LOOP), Outcome::UnsafePath);
        assert_eq!(leaf_open_error(Errno::NOENT), Outcome::Missing);
        assert_eq!(leaf_open_error(Errno::LOOP), Outcome::UnsafePath);
        assert_eq!(leaf_open_error(Errno::IO), Outcome::Failed);
        for error in [Errno::NOSPC, Errno::DQUOT, Errno::IO] {
            assert_eq!(old_copy_error(error), Outcome::RecoveryFailed);
        }
        assert_eq!(old_copy_error(Errno::PERM), Outcome::PermissionDenied);
        assert_eq!(old_copy_error(Errno::NOSYS), Outcome::Unsupported);
        assert_eq!(candidate_create_error(Errno::NOSPC), Outcome::StageFailed);
        assert_eq!(
            candidate_create_error(Errno::PERM),
            Outcome::PermissionDenied
        );
        assert_eq!(candidate_create_error(Errno::INVAL), Outcome::Unsupported);
        assert_eq!(
            temp_fchmod_error(TempKind::Old, Errno::IO),
            Outcome::RecoveryFailed
        );
        assert_eq!(
            temp_fchmod_error(TempKind::New, Errno::IO),
            Outcome::StageFailed
        );
        assert_eq!(
            temp_fchmod_error(TempKind::New, Errno::PERM),
            Outcome::PermissionDenied
        );
        assert_eq!(
            temp_fstat_error(TempKind::Old, Errno::IO),
            Outcome::RecoveryFailed
        );
        assert_eq!(
            temp_fstat_error(TempKind::New, Errno::IO),
            Outcome::StageFailed
        );
        assert_eq!(
            candidate_metadata_error(Errno::PERM),
            Outcome::PermissionDenied
        );
        assert_eq!(candidate_metadata_error(Errno::NOSYS), Outcome::Unsupported);
        assert_eq!(candidate_metadata_error(Errno::IO), Outcome::UnsafeMetadata);
        for (error, expected) in [
            (Errno::ACCESS, Outcome::PermissionDenied),
            (Errno::PERM, Outcome::PermissionDenied),
            (Errno::XDEV, Outcome::Unsupported),
            (Errno::INVAL, Outcome::Unsupported),
            (Errno::NOSYS, Outcome::Unsupported),
            (Errno::OPNOTSUPP, Outcome::Unsupported),
            (Errno::NOSPC, Outcome::StageFailed),
            (Errno::DQUOT, Outcome::StageFailed),
            (Errno::IO, Outcome::StageFailed),
        ] {
            assert_eq!(rename_not_published_error(error), expected);
        }
        assert_eq!(temp_fsync_error(Errno::IO), Outcome::StageFailed);
    }
}
