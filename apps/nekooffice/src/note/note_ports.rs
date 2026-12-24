//! Injected file ports shared by note UI flows.

use std::sync::Arc;

use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::{ExistingFileCheckPort, SelectedFilePort, SelectedFileReadPort};

#[derive(Clone)]
pub(crate) struct NoteFilePorts {
    pub(crate) selected: Arc<dyn SelectedFilePort>,
    pub(crate) existing: Arc<dyn ExistingFileCheckPort>,
    pub(crate) read: Arc<dyn SelectedFileReadPort>,
    pub(crate) existing_replace: Arc<dyn ExistingFileReplacePort>,
}

impl NoteFilePorts {
    pub(crate) fn new(
        selected: Arc<dyn SelectedFilePort>,
        existing: Arc<dyn ExistingFileCheckPort>,
        read: Arc<dyn SelectedFileReadPort>,
    ) -> Self {
        Self {
            selected,
            existing,
            read,
            existing_replace: crate::startup_migration::unavailable_existing_file_replace_port(),
        }
    }

    pub(crate) fn with_existing_replace_port(
        mut self,
        existing_replace: Arc<dyn ExistingFileReplacePort>,
    ) -> Self {
        self.existing_replace = existing_replace;
        self
    }
}
