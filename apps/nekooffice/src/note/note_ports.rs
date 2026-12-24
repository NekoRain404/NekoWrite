//! Injected file ports shared by note UI flows.

use std::sync::Arc;

use nekooffice_platform::{ExistingFileCheckPort, SelectedFilePort, SelectedFileReadPort};

#[derive(Clone)]
pub(crate) struct NoteFilePorts {
    pub(crate) selected: Arc<dyn SelectedFilePort>,
    pub(crate) existing: Arc<dyn ExistingFileCheckPort>,
    pub(crate) read: Arc<dyn SelectedFileReadPort>,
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
        }
    }
}
