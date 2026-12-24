//! Unavailable default selected/existing file ports for startup props.
//!
//! Keeping these fail-closed adapters out of `startup_migration.rs` keeps the
//! root constructor within its line budget while sharing one default pointer
//! per port for `AppProps` equality.

use std::sync::Arc;

use nekooffice_platform::{
    CancelFlag, ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    SelectedFilePort, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};

pub(crate) type SharedSelectedFilePort = Arc<dyn SelectedFilePort>;
pub(crate) type SharedExistingFilePort = Arc<dyn ExistingFileCheckPort>;

struct UnavailableSelectedFilePort;

impl SelectedFilePort for UnavailableSelectedFilePort {
    fn write_new_file(
        &self,
        _request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        SelectedFileWriteOutcome::Unavailable
    }
}

pub(crate) fn unavailable_selected_file_port() -> SharedSelectedFilePort {
    static DEFAULT: std::sync::OnceLock<SharedSelectedFilePort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableSelectedFilePort)))
}

struct UnavailableExistingFilePort;

impl ExistingFileCheckPort for UnavailableExistingFilePort {
    fn check_existing(
        &self,
        _request: &ExistingFileCheckRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome {
        ExistingFileCheckOutcome::Unavailable
    }
}

pub(crate) fn unavailable_existing_file_port() -> SharedExistingFilePort {
    static DEFAULT: std::sync::OnceLock<SharedExistingFilePort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableExistingFilePort)))
}
