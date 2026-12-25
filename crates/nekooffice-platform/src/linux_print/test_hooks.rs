//! Test-only hooks for deterministic print-seam failures and races.
//!
//! This module is compiled only under `cfg(test)`; production builds contain
//! no switches, environment lookups or fault-injection paths.

use std::path::Path;

use nekooffice_storage::selected_file::CancelFlag;

type Hook = Box<dyn Fn() + Send + Sync>;
type PathHook = Box<dyn Fn(&Path) + Send + Sync>;

#[derive(Default)]
pub(crate) struct TestHooks {
    pub(crate) after_source_open: Option<Hook>,
    pub(crate) cancel_after_first_chunk: Option<CancelFlag>,
    pub(crate) fail_source_read_after_first_chunk: bool,
    pub(crate) fail_temp_write_after_first_chunk: bool,
    pub(crate) force_temp_name: Option<String>,
    pub(crate) collide_all_attempts: bool,
    pub(crate) fail_mkdir: bool,
    pub(crate) fail_dir_open: bool,
    pub(crate) fail_dir_fstat: bool,
    pub(crate) fail_dir_fchmod: bool,
    pub(crate) fail_file_open: bool,
    pub(crate) fail_file_fchmod: bool,
    pub(crate) fail_file_unlink: bool,
    pub(crate) fail_rmdir: bool,
    pub(crate) after_copy: Option<Hook>,
    pub(crate) before_cleanup: Option<PathHook>,
    pub(crate) cancel_during_cleanup: Option<CancelFlag>,
}

impl TestHooks {
    pub(crate) fn after_source_open(&self) {
        if let Some(hook) = self.after_source_open.as_ref() {
            hook();
        }
    }

    pub(crate) fn after_copy_chunk(&self) {
        if let Some(flag) = self.cancel_after_first_chunk.as_ref() {
            flag.cancel();
        }
    }

    pub(crate) fn after_copy(&self) {
        if let Some(hook) = self.after_copy.as_ref() {
            hook();
        }
    }

    pub(crate) fn before_cleanup(&self, path: &Path) {
        if let Some(hook) = self.before_cleanup.as_ref() {
            hook(path);
        }
    }

    pub(crate) fn cancel_during_cleanup(&self) {
        if let Some(flag) = self.cancel_during_cleanup.as_ref() {
            flag.cancel();
        }
    }
}
