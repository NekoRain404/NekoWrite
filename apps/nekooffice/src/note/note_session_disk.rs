//! Disk-backed Markdown open: one atomic session step creates/reuses tabs,
//! binds the target/baseline and records path/object alias mappings only after
//! the format consistency check succeeds.

use nekooffice_docs::{
    ActiveView, CloseProgress, DocumentId, OpenId, OpenResult, Refusal, SaveTargetId,
};
use nekooffice_note::{NoteSource, TextHistory};
use nekooffice_platform::{SelectedFileReadSnapshot, SelectedFileTarget};

use super::TabTitleKind;
use super::note_open::{MAX_OPEN_BYTES, OpenedNote};
use super::note_session::{BoundTarget, NoteSession, NoteTabState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiskOpenOutcome {
    Opened,
    Activated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiskOpenFailure {
    InvalidText,
    TooLarge,
    StateChanged,
    SequenceExhausted,
    FormatConflict,
    Failed,
}

impl NoteSession {
    /// Active alias for an already-open path, if any. A stale map entry is
    /// ignored here; `open_disk_file` removes stale entries before writing.
    pub(crate) fn disk_tab_for_path(&self, target: &SelectedFileTarget) -> Option<OpenId> {
        let open = *self.disk_paths.get(target.as_os_str())?;
        (self.tabs.contains_key(&open) && self.workspace.snapshot(open).is_some()).then_some(open)
    }

    fn activate_existing_disk(&mut self, open: OpenId) -> Result<(), DiskOpenFailure> {
        if self.workspace.active() == ActiveView::Document(open) {
            return Ok(());
        }
        match self.workspace.activate_document(open) {
            Ok(()) => Ok(()),
            Err(Refusal::InputPending(_)) => Err(DiskOpenFailure::StateChanged),
            Err(_) => Err(DiskOpenFailure::Failed),
        }
    }

    fn discard_failed_open(&mut self, open: OpenId) {
        let progress = self.workspace.begin_close(open);
        if let CloseProgress::Done(closed) = progress {
            for id in closed {
                self.tabs.remove(&id);
                self.remove_closed_disk_tabs(&[id]);
            }
        }
    }

    /// Atomic disk open. Path hits and full-object-id alias hits activate the
    /// existing tab without touching its title/body/dirty/target/baseline;
    /// format conflicts write no mapping at all.
    pub(crate) fn open_disk_file(
        &mut self,
        opened: OpenedNote,
        target: SelectedFileTarget,
        target_id: SaveTargetId,
        snapshot: SelectedFileReadSnapshot,
    ) -> Result<DiskOpenOutcome, DiskOpenFailure> {
        if self.can_begin_open().is_err() {
            return Err(DiskOpenFailure::StateChanged);
        }
        let OpenedNote {
            kind,
            title: display_title,
            raw_title,
            source,
        } = opened;
        let format = kind.document_format();
        let path_key = target.as_os_str().to_os_string();
        if let Some(&mapped) = self.disk_paths.get(&path_key) {
            let valid =
                self.tabs.contains_key(&mapped) && self.workspace.snapshot(mapped).is_some();
            if valid {
                let existing_format = self.workspace.snapshot(mapped).map(|snap| snap.format);
                if existing_format != Some(format) {
                    return Err(DiskOpenFailure::FormatConflict);
                }
                self.activate_existing_disk(mapped)?;
                return Ok(DiskOpenOutcome::Activated);
            }
            self.disk_paths.remove(&path_key);
        }
        if let Some(&mapped) = self.disk_objects.get(snapshot.object()) {
            let existing = self
                .tabs
                .contains_key(&mapped)
                .then(|| self.workspace.snapshot(mapped))
                .flatten();
            match existing {
                Some(snap) => {
                    if snap.format != format {
                        return Err(DiskOpenFailure::FormatConflict);
                    }
                    self.activate_existing_disk(mapped)?;
                    self.disk_paths.insert(path_key.clone(), mapped);
                    self.disk_documents.insert(path_key, snap.doc_id);
                    return Ok(DiskOpenOutcome::Activated);
                }
                None => {
                    self.disk_objects.remove(snapshot.object());
                }
            }
        }
        // The flow parsed and decoded the snapshot bytes once; this keeps the
        // session's pure defensive checks without a second UTF-8 copy.
        if u64::try_from(source.len()).unwrap_or(u64::MAX) > MAX_OPEN_BYTES {
            return Err(DiskOpenFailure::TooLarge);
        }
        if source.contains('\0') {
            return Err(DiskOpenFailure::InvalidText);
        }
        let retained = self.disk_documents.get(&path_key).cloned();
        let (document_id, next_document) = match retained {
            Some(document_id) => (document_id, None),
            None => {
                let next = self
                    .next_document_seq
                    .checked_add(1)
                    .ok_or(DiskOpenFailure::SequenceExhausted)?;
                (DocumentId::new(format!("note-{next}")), Some(next))
            }
        };
        let next_display = self
            .next_display_number
            .checked_add(1)
            .ok_or(DiskOpenFailure::SequenceExhausted)?;
        // Defensive Activated/FormatConflict paths must not rewrite the
        // existing tab's title/target/baseline, so check the stable document
        // identity before calling docs `open_document`.
        if let Some(existing) = self
            .workspace
            .tabs()
            .into_iter()
            .find(|snap| snap.doc_id == document_id)
        {
            if existing.format != format {
                return Err(DiskOpenFailure::FormatConflict);
            }
            self.activate_existing_disk(existing.open)?;
            return Ok(DiskOpenOutcome::Activated);
        }
        match self
            .workspace
            .open_document(document_id.clone(), display_title, format)
        {
            OpenResult::Opened(open) => {
                if self
                    .workspace
                    .bind_save_target(open, target_id.clone())
                    .is_err()
                {
                    self.discard_failed_open(open);
                    return Err(DiskOpenFailure::Failed);
                }
                let object = snapshot.object().clone();
                let baseline = snapshot.baseline().clone();
                self.tabs.insert(
                    open,
                    NoteTabState {
                        display: next_display,
                        source: NoteSource::from_source(&source),
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::Literal,
                        opened_copy: false,
                        opened_disk: true,
                        raw_title,
                        history: TextHistory::default(),
                        bound_target: Some(BoundTarget {
                            target_id,
                            target,
                            baseline: Some(baseline),
                        }),
                    },
                );
                if let Some(next) = next_document {
                    self.next_document_seq = next;
                }
                self.next_display_number = next_display;
                self.disk_paths.insert(path_key.clone(), open);
                self.disk_objects.insert(object, open);
                self.disk_documents.insert(path_key, document_id);
                Ok(DiskOpenOutcome::Opened)
            }
            OpenResult::Activated(_) => Ok(DiskOpenOutcome::Activated),
            OpenResult::FormatConflict(_, _, _) => Err(DiskOpenFailure::FormatConflict),
            OpenResult::InputPending(_) => Err(DiskOpenFailure::StateChanged),
            OpenResult::IdentityExhausted => Err(DiskOpenFailure::SequenceExhausted),
            OpenResult::CreationNotAllowed(_) | OpenResult::AlreadyOpen(_) => {
                Err(DiskOpenFailure::Failed)
            }
        }
    }

    /// Drop active path/object aliases for closed tabs while preserving each
    /// path's stable DocumentId for a later reopen.
    pub(crate) fn remove_closed_disk_tabs(&mut self, closed: &[OpenId]) {
        self.disk_paths.retain(|_, open| !closed.contains(open));
        self.disk_objects.retain(|_, open| !closed.contains(open));
    }

    pub(crate) fn clear_disk_mappings(&mut self) {
        self.disk_paths.clear();
        self.disk_objects.clear();
        self.disk_documents.clear();
    }
}
