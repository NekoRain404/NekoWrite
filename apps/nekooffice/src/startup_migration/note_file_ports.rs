//! Unavailable default selected/existing file ports for startup props.
//!
//! Keeping these fail-closed adapters out of `startup_migration.rs` keeps the
//! root constructor within its line budget while sharing one default pointer
//! per port for `AppProps` equality.

use std::sync::Arc;

use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort,
};
use nekooffice_platform::tex_project::{
    TexProjectMainOutcome, TexProjectMainRefusal, TexProjectMainRequest, TexProjectPort,
    TexProjectSnapshotOutcome, TexProjectSnapshotRefusal, TexProjectSnapshotRequest,
};
use nekooffice_platform::{
    CancelFlag, ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    SelectedFilePort, SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
    SelectedFileWriteOutcome, SelectedFileWriteRequest,
};

pub(crate) type SharedSelectedFilePort = Arc<dyn SelectedFilePort>;
pub(crate) type SharedExistingFilePort = Arc<dyn ExistingFileCheckPort>;
pub(crate) type SharedExistingFileReplacePort = Arc<dyn ExistingFileReplacePort>;
pub(crate) type SharedSelectedFileReadPort = Arc<dyn SelectedFileReadPort>;
pub(crate) type SharedTexProjectPort = Arc<dyn TexProjectPort>;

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

struct UnavailableExistingFileReplacePort;

impl ExistingFileReplacePort for UnavailableExistingFileReplacePort {
    fn replace_existing(
        &self,
        _request: &nekooffice_platform::existing_file_replace::ExistingFileReplaceRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        ExistingFileReplaceOutcome::Unavailable
    }
}

pub(crate) fn unavailable_existing_file_replace_port() -> SharedExistingFileReplacePort {
    static DEFAULT: std::sync::OnceLock<SharedExistingFileReplacePort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableExistingFileReplacePort)))
}

struct UnavailableSelectedFileReadPort;

impl SelectedFileReadPort for UnavailableSelectedFileReadPort {
    fn read_existing_file(
        &self,
        _request: &SelectedFileReadRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileReadOutcome {
        SelectedFileReadOutcome::Unavailable
    }
}

pub(crate) fn unavailable_selected_file_read_port() -> SharedSelectedFileReadPort {
    static DEFAULT: std::sync::OnceLock<SharedSelectedFileReadPort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableSelectedFileReadPort)))
}

struct UnavailableTexProjectPort;

impl TexProjectPort for UnavailableTexProjectPort {
    fn read_snapshot(
        &self,
        _request: &TexProjectSnapshotRequest,
        _cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable)
    }

    fn read_main(
        &self,
        _request: &TexProjectMainRequest,
        _cancel: &CancelFlag,
    ) -> TexProjectMainOutcome {
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unavailable)
    }
}

pub(crate) fn unavailable_tex_project_port() -> SharedTexProjectPort {
    static DEFAULT: std::sync::OnceLock<SharedTexProjectPort> = std::sync::OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(UnavailableTexProjectPort)))
}
