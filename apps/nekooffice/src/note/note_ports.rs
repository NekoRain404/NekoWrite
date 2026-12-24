//! Injected file ports shared by note UI flows.

use std::sync::Arc;

use nekooffice_platform::{ExistingFileCheckPort, SelectedFilePort};

#[derive(Clone)]
pub(crate) struct NoteFilePorts {
    pub(crate) selected: Arc<dyn SelectedFilePort>,
    pub(crate) existing: Arc<dyn ExistingFileCheckPort>,
}

impl NoteFilePorts {
    pub(crate) fn new(
        selected: Arc<dyn SelectedFilePort>,
        existing: Arc<dyn ExistingFileCheckPort>,
    ) -> Self {
        Self { selected, existing }
    }
}
