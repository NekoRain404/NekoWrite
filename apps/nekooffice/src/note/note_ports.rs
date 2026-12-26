//! Injected file ports shared by note UI flows.

use std::sync::Arc;

use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::tex_project::TexProjectPort;
use nekooffice_platform::{ExistingFileCheckPort, SelectedFilePort, SelectedFileReadPort};
use nekooffice_writer::{WordcraftCodec, WriterCodecPort};

use crate::startup_migration::root_session::{
    HistoryAccess, TrashAccess, UnavailableHistoryAccess, UnavailableTrashAccess,
};

#[derive(Clone)]
pub(crate) struct NoteFilePorts {
    pub(crate) selected: Arc<dyn SelectedFilePort>,
    pub(crate) existing: Arc<dyn ExistingFileCheckPort>,
    pub(crate) read: Arc<dyn SelectedFileReadPort>,
    pub(crate) tex_project: Arc<dyn TexProjectPort>,
    pub(crate) writer_codec: Arc<dyn WriterCodecPort>,
    pub(crate) existing_replace: Arc<dyn ExistingFileReplacePort>,
    pub(crate) history: Arc<dyn HistoryAccess>,
    pub(crate) trash: Arc<dyn TrashAccess>,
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
            tex_project: crate::startup_migration::unavailable_tex_project_port(),
            writer_codec: Arc::new(WordcraftCodec),
            existing_replace: crate::startup_migration::unavailable_existing_file_replace_port(),
            history: Arc::new(UnavailableHistoryAccess),
            trash: Arc::new(UnavailableTrashAccess),
        }
    }

    pub(crate) fn with_tex_project_port(mut self, port: Arc<dyn TexProjectPort>) -> Self {
        self.tex_project = port;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_writer_codec_port(mut self, port: Arc<dyn WriterCodecPort>) -> Self {
        self.writer_codec = port;
        self
    }

    pub(crate) fn with_existing_replace_port(
        mut self,
        existing_replace: Arc<dyn ExistingFileReplacePort>,
    ) -> Self {
        self.existing_replace = existing_replace;
        self
    }

    pub(crate) fn with_trash_access(mut self, trash: Arc<dyn TrashAccess>) -> Self {
        self.trash = trash;
        self
    }

    pub(crate) fn with_history_access(mut self, history: Arc<dyn HistoryAccess>) -> Self {
        self.history = history;
        self
    }
}
