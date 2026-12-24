//! Linux read-only selected-file open adapter (NKO-101/103/106/119).

mod inspect;
mod mapping;
#[cfg(test)]
mod tests;

use nekooffice_storage::selected_file::CancelFlag;
use nekooffice_storage::selected_file_read::{
    SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
};

/// Stateless Linux provider for the read-only selected-file open port.
pub struct LinuxSelectedFileReadPort;

impl LinuxSelectedFileReadPort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxSelectedFileReadPort {
    fn default() -> Self {
        Self
    }
}

impl SelectedFileReadPort for LinuxSelectedFileReadPort {
    fn read_existing_file(
        &self,
        request: &SelectedFileReadRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileReadOutcome {
        inspect::read_existing(request, cancel)
    }
}
