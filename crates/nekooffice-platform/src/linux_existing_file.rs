//! Linux read-only existing-target check adapter (NKO-101/102/103 B slice).
//!
//! This adapter never writes, creates temporary files, renames or fsyncs. It
//! opens one authorized parent directory, checks the exact single-link regular
//! leaf and compares its identity/content with the supplied creation baseline.

mod inspect;
mod mapping;
mod open;
#[cfg(test)]
mod tests;

use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
};
use nekooffice_storage::selected_file::CancelFlag;

/// Stateless Linux provider for the read-only existing-file check port.
pub struct LinuxExistingFilePort;

impl LinuxExistingFilePort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxExistingFilePort {
    fn default() -> Self {
        Self
    }
}

impl ExistingFileCheckPort for LinuxExistingFilePort {
    fn check_existing(
        &self,
        request: &ExistingFileCheckRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome {
        inspect::check_existing(request, cancel)
    }
}
