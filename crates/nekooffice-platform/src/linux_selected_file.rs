//! Linux OS adapter for the NKO-101/103 "save a copy as a new file" port.
//!
//! Every call opens the validated raw parent directory exactly once with
//! `openat2(AT_FDCWD, parent, O_RDONLY | O_DIRECTORY | O_CLOEXEC,
//! RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS)`; mount crossings stay
//! allowed, and any open failure fails closed with the frozen errno mapping
//! instead of falling back to a plain open or creating parents.
//!
//! After opening the parent, an existing leaf of any type is reported as
//! `TargetExists` without opening, following or blocking on it. A new leaf is
//! created only through the existing create-only [`LinuxFileCommitPort`]
//! (`O_TMPFILE` + `linkat(AT_EMPTY_PATH)`) and the shared commit state
//! machine with an `Absent` baseline, non-zero attempt tick and the caller's
//! cancellation flag. This adapter never parses note content or touches
//! in-memory tabs.

mod commit;
mod mapping;
mod open;
#[cfg(test)]
mod tests;

use nekooffice_storage::selected_file::{
    CancelFlag, SelectedFileCreation, SelectedFilePort, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};

/// Stateless Linux provider for the selected-file create-only port. Every call
/// opens its own parent directory fd and keeps no environment or global state.
pub struct LinuxSelectedFilePort;

impl LinuxSelectedFilePort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxSelectedFilePort {
    fn default() -> Self {
        Self
    }
}

impl SelectedFilePort for LinuxSelectedFilePort {
    fn write_new_file(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        commit::write_new_file(request, cancel)
    }

    fn write_new_file_with_baseline(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileCreation {
        commit::write_new_file_with_baseline(request, cancel)
    }
}
