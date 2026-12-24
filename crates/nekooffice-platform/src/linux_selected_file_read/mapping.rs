//! Frozen errno and boundary mappings for the read-only selected-file port.

use nekooffice_storage::selected_file_read::SelectedFileReadOutcome as Outcome;
use rustix::io::Errno;

pub(super) fn map_parent_open_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::ParentMissing,
        Errno::NOTDIR => Outcome::ParentNotDirectory,
        Errno::LOOP => Outcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Unavailable,
    }
}

pub(super) fn map_leaf_stat_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::Missing,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Failed,
    }
}

pub(super) fn map_leaf_open_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::Missing,
        Errno::LOOP => Outcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Failed,
    }
}

pub(super) fn map_post_stat_error(error: Errno) -> Outcome {
    match error {
        Errno::NOENT => Outcome::Changed,
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => Outcome::Unsupported,
        _ => Outcome::Failed,
    }
}
