//! NKO-119 OS adapter slices for Linux: the create-only file commit port,
//! relative-target binding into an authorized directory, and the native host
//! seam. Other targets fail to compile rather than expose a placeholder
//! adapter that cannot provide Linux's guarantees.
#![forbid(unsafe_code)]

#[cfg(not(target_os = "linux"))]
compile_error!(
    "nekooffice-platform currently provides only Linux adapters; other targets must add their own verified adapter"
);

#[cfg(target_os = "linux")]
mod linux_create_target;
#[cfg(target_os = "linux")]
mod linux_engine_pack;
#[cfg(target_os = "linux")]
mod linux_existing_file;
#[cfg(target_os = "linux")]
mod linux_existing_file_replace;
#[cfg(target_os = "linux")]
mod linux_file_commit;
#[cfg(target_os = "linux")]
mod linux_file_observation;
#[cfg(target_os = "linux")]
mod linux_file_open;
#[cfg(target_os = "linux")]
mod linux_fresh_root;
#[cfg(target_os = "linux")]
mod linux_marker_slot;
#[cfg(target_os = "linux")]
mod linux_root_inventory;
#[cfg(target_os = "linux")]
mod linux_tex_project;
#[cfg(target_os = "linux")]
pub mod trash {
    pub use crate::linux_trash::*;
    pub use nekooffice_storage::trash::TrashState;
}
mod linux_save_history;
mod linux_trash;
#[cfg(target_os = "linux")]
pub use linux_save_history::content_fingerprint as history_content_fingerprint;
#[cfg(target_os = "linux")]
pub use linux_trash::{
    LinuxTrashPort, TrashCaptureOutcome, TrashCaptureRequest, TrashCaptureUnknown, TrashCaptured,
    TrashDeleteOutcome, TrashEntryInfo, TrashListOutcome, TrashPort, TrashRecoverOutcome,
    TrashRefusal, TrashRestoreOutcome, TrashRetireOutcome, TrashRootEpoch,
};
#[cfg(target_os = "linux")]
mod linux_selected_file;
#[cfg(target_os = "linux")]
mod linux_selected_file_read;
#[cfg(target_os = "linux")]
mod linux_verified_root;
#[cfg(target_os = "linux")]
pub mod startup_probe;
#[cfg(target_os = "linux")]
mod startup_storage;
#[cfg(target_os = "linux")]
pub use linux_create_target::{LinuxCreateTargetError, bind_new_file};
#[cfg(target_os = "linux")]
pub use linux_engine_pack::{LinuxEnginePackOpenError, LinuxEnginePackScope};
#[cfg(target_os = "linux")]
pub use linux_existing_file::LinuxExistingFilePort;
#[cfg(target_os = "linux")]
pub use linux_existing_file_replace::LinuxExistingFileReplacePort;
#[cfg(target_os = "linux")]
pub use linux_file_commit::{LinuxFileCommitError, LinuxFileCommitPort};
#[cfg(target_os = "linux")]
pub use linux_fresh_root::LinuxFreshRootPort;
#[cfg(target_os = "linux")]
pub use linux_marker_slot::LinuxMarkerSlotPort;
#[cfg(target_os = "linux")]
pub use linux_root_inventory::LinuxRootInventoryPort;
#[cfg(target_os = "linux")]
pub use linux_selected_file::LinuxSelectedFilePort;
#[cfg(target_os = "linux")]
pub use linux_selected_file_read::LinuxSelectedFileReadPort;
#[cfg(target_os = "linux")]
pub use linux_tex_project::LinuxTexProjectPort;
#[cfg(target_os = "linux")]
pub use linux_verified_root::{
    LinuxVerifiedRootPort, RootCurrentState, RootIdentity, SettingsPortError,
    UnavailableVerifiedRootPort, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome,
    VerifiedRootPort, VerifiedRootRefusal,
};
#[cfg(target_os = "linux")]
pub use nekooffice_storage::Fingerprint;
#[cfg(target_os = "linux")]
pub use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    ExistingFileCheckRequestError, MAX_EXISTING_FILE_BYTES,
};
#[cfg(target_os = "linux")]
pub use nekooffice_storage::existing_file_replace;
#[cfg(target_os = "linux")]
pub use nekooffice_storage::fresh_root::CancelFlag;
#[cfg(target_os = "linux")]
pub use nekooffice_storage::save_history;
#[cfg(target_os = "linux")]
pub use nekooffice_storage::selected_file::{
    CreatedFileBaseline, CreatedFileBaselineError, MAX_SELECTED_FILE_BYTES,
    MAX_SELECTED_FILE_NAME_BYTES, SelectedFileCreation, SelectedFilePort, SelectedFileTarget,
    SelectedFileTargetError, SelectedFileWriteOutcome, SelectedFileWriteRequest,
    SelectedFileWriteRequestError,
};
#[cfg(target_os = "linux")]
pub use nekooffice_storage::selected_file_read::{
    SelectedFileObjectId, SelectedFileObjectIdError, SelectedFileReadOutcome, SelectedFileReadPort,
    SelectedFileReadRequest, SelectedFileReadRequestError, SelectedFileReadSnapshot,
    SelectedFileReadSnapshotError,
};
#[cfg(target_os = "linux")]
pub use nekooffice_storage::settings;
#[cfg(target_os = "linux")]
pub use nekooffice_storage::tex_project;

#[cfg(target_os = "linux")]
pub mod linux_system_locale;
pub mod system_locale;
#[cfg(target_os = "linux")]
pub use linux_system_locale::LinuxSystemLocalePort;

pub mod host;
pub mod linux_system_appearance;
pub mod system_appearance;
pub use linux_system_appearance::LinuxSystemAppearancePort;

#[cfg(target_os = "linux")]
pub mod linux_host;

pub mod linux_fonts;

#[cfg(target_os = "linux")]
pub mod linux_print;
pub mod print_service;

#[cfg(target_os = "linux")]
pub use linux_print::{
    LinuxLpPrintService, LpCommandRunner, LpExitStatus, LpInvocation, LpRunOutcome,
    SystemLpCommandRunner, TempBaseError,
};
pub use print_service::{
    LP_SUBMIT_TIMEOUT, MAX_LP_OUTPUT_BYTES, MAX_PRINT_JOB_ID_BYTES, MAX_PRINT_JOB_TITLE_BYTES,
    MAX_PRINT_PDF_BYTES, MAX_PRINT_PRINTER_NAME_BYTES, PrintJobId, PrintRequestError,
    PrintServiceFailure, PrintServiceOutcome, PrintServicePort, PrintServiceRequest,
    PrintServiceStage, PrintTempCleanup, PrintUnknownReason,
};
