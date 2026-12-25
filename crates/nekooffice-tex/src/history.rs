//! Exact shared-piece snapshots for model-owned undo and redo.

use crate::source::{MAX_UNDO_BYTES, MAX_UNDO_ENTRIES, SourceState, TexSource};

impl TexSource {
    pub fn undo(&mut self) -> bool {
        let Some(target) = self.undo.pop() else {
            return false;
        };
        let previous = core::mem::replace(&mut self.current, target);
        self.bump_state();
        self.redo.push(previous);
        enforce_history_budget(self);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(target) = self.redo.pop() else {
            return false;
        };
        let previous = core::mem::replace(&mut self.current, target);
        self.bump_state();
        self.undo.push(previous);
        enforce_history_budget(self);
        true
    }
}

/// Both stacks share one byte and entry budget. New edits clear redo before
/// this runs; oldest retained undo states go first, then farthest redo states.
pub(crate) fn enforce_history_budget(source: &mut TexSource) {
    while history_bytes(source) > MAX_UNDO_BYTES
        || source.undo.len() + source.redo.len() > MAX_UNDO_ENTRIES
    {
        if !source.undo.is_empty() {
            source.undo.remove(0);
        } else if !source.redo.is_empty() {
            source.redo.remove(0);
        } else {
            break;
        }
    }
}

fn history_bytes(source: &TexSource) -> usize {
    source
        .undo
        .iter()
        .chain(source.redo.iter())
        .map(|state: &SourceState| state.byte_len)
        .sum()
}

#[cfg(test)]
mod shared_piece_tests {
    use std::sync::Arc;

    use crate::source::{EditOutcome, TexSource};

    #[test]
    fn edits_share_unchanged_original_pieces_and_prepare_does_not_clone_history() {
        let mut source = TexSource::from_bytes(b"prefix\r\nunknown\r\nsuffix").unwrap();
        let original = source.current.pieces[0].bytes.clone();
        source.apply_view_change("PREFIX\nunknown\nsuffix").unwrap();
        assert!(
            source.undo[0]
                .pieces
                .iter()
                .any(|piece| Arc::ptr_eq(&piece.bytes, &original))
        );
        assert!(source.current.pieces.iter().any(|piece| {
            Arc::ptr_eq(&piece.bytes, &original) && piece.bytes().windows(6).any(|w| w == b"suffix")
        }));
        source.apply_view_change("middle").unwrap();
        let history_pointers: Vec<_> = source
            .undo
            .iter()
            .map(|state| state.pieces.as_ptr())
            .collect();
        let prepared = source.prepare_change("next").unwrap();
        let after: Vec<_> = source
            .undo
            .iter()
            .map(|state| state.pieces.as_ptr())
            .collect();
        assert_eq!(history_pointers, after);
        assert_eq!(source.commit_prepared(prepared), EditOutcome::Changed);
        assert_eq!(source.undo.len(), 3);
    }

    #[test]
    fn prepared_edits_become_stale_after_undo_and_redo() {
        let mut source = TexSource::from_bytes(b"base").unwrap();
        assert_eq!(
            source.apply_view_change("one").unwrap(),
            EditOutcome::Changed
        );
        let before_undo = source.prepare_change("two").unwrap();
        assert!(source.undo());
        assert_eq!(source.commit_prepared(before_undo), EditOutcome::Unchanged);
        assert_eq!(source.bytes(), b"base");
        assert_eq!(source.view(), "base");
        assert!(source.can_redo());

        assert!(source.redo());
        let before_redo_cycle = source.prepare_change("two").unwrap();
        assert!(source.undo());
        assert!(source.redo());
        assert_eq!(
            source.commit_prepared(before_redo_cycle),
            EditOutcome::Unchanged
        );
        assert_eq!(source.bytes(), b"one");
        assert_eq!(source.view(), "one");
    }

    #[test]
    fn stale_and_cross_source_prepared_edits_are_not_installed() {
        let mut first = TexSource::from_bytes(b"base").unwrap();
        let stale = first.prepare_change("stale").unwrap();
        let mut second = TexSource::from_bytes(b"other").unwrap();
        assert_eq!(second.commit_prepared(stale), EditOutcome::Unchanged);
        assert_eq!(second.bytes(), b"other");

        let stale = first.prepare_change("stale").unwrap();
        assert_eq!(
            first.apply_view_change("newer").unwrap(),
            EditOutcome::Changed
        );
        assert_eq!(first.commit_prepared(stale), EditOutcome::Unchanged);
        assert_eq!(first.bytes(), b"newer");
        assert_eq!(first.undo.len(), 1);
        assert!(!first.can_redo());
        assert!(first.undo());
        assert_eq!(first.bytes(), b"base");
    }
}
