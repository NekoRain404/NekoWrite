//! Shared in-memory document and display identity allocation for Note and TeX.

use nekooffice_docs::DocumentId;

use super::NoteError;
use super::note_session::NoteSession;

impl NoteSession {
    pub(super) fn next_identity(&self, prefix: &str) -> Result<(DocumentId, u64, u64), NoteError> {
        let next_document = self
            .next_document_seq
            .checked_add(1)
            .ok_or(NoteError::SequenceExhausted)?;
        let next_display = self
            .next_display_number
            .checked_add(1)
            .ok_or(NoteError::SequenceExhausted)?;
        Ok((
            DocumentId::new(format!("{prefix}-{next_document}")),
            next_document,
            next_display,
        ))
    }

    pub(super) fn accept_identity(&mut self, document: u64, display: u64) {
        self.next_document_seq = document;
        self.next_display_number = display;
    }
}
