//! Pure in-memory body-level undo/redo history for one note tab (NKO-101/103).
//!
//! One `TextHistory` belongs to one note tab and stores only editable body
//! snapshots: never the envelope prefix, path, identity or any file state.
//! Callers only record after the document layer accepted an edit and only
//! commit after the accepted edit succeeded and the target was cloned, so
//! the commit methods themselves cannot fail. There is no IO, timer or
//! background work, and `Debug` exposes only entry and byte counts.

use std::fmt;

/// Maximum number of snapshots held across both stacks combined.
pub const MAX_HISTORY_ENTRIES: usize = 64;

/// Maximum total UTF-8 byte length of all stored snapshots across both
/// stacks combined.
pub const MAX_HISTORY_BYTES: usize = 8_388_608;

/// Result of recording one accepted body change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome {
    /// The previous body was pushed onto the undo stack.
    Recorded,
    /// The bodies were identical; both stacks stayed untouched.
    Unchanged,
    /// The previous body exceeded [`MAX_HISTORY_BYTES`]; both stacks were
    /// cleared and no entry was stored.
    ClearedOversized,
}

/// Bounded body-level undo/redo stack pair for one note tab.
///
/// Entries are stored oldest-first in both stacks, so the most recent
/// snapshot is at the back. `undo_bytes` and `redo_bytes` cache the UTF-8
/// byte sums so the combined byte limit is always enforced in O(1) checks.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TextHistory {
    undo: Vec<String>,
    redo: Vec<String>,
    undo_bytes: usize,
    redo_bytes: usize,
}

impl fmt::Debug for TextHistory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print body text: history contents are user document text.
        f.debug_struct("TextHistory")
            .field("entries", &self.total_entries())
            .field("bytes", &self.total_bytes())
            .finish()
    }
}

impl TextHistory {
    /// Record one accepted body change from `before` to `after`.
    ///
    /// Identical bodies are an `Unchanged` no-op. Otherwise `before` is
    /// pushed onto the undo stack, the redo branch is cleared, and the
    /// oldest undo entries are dropped until both limits hold. A single
    /// `before` larger than [`MAX_HISTORY_BYTES`] clears both stacks and is
    /// reported as `ClearedOversized`; later smaller edits can record again.
    pub fn record_change(&mut self, before: &str, after: &str) -> RecordOutcome {
        if before == after {
            return RecordOutcome::Unchanged;
        }
        if before.len() > MAX_HISTORY_BYTES {
            self.undo.clear();
            self.redo.clear();
            self.undo_bytes = 0;
            self.redo_bytes = 0;
            return RecordOutcome::ClearedOversized;
        }

        self.undo.push(before.to_owned());
        self.undo_bytes += before.len();
        self.redo.clear();
        self.redo_bytes = 0;

        // The redo stack is empty here, so only undo can exceed the limits.
        while self.exceeds_limits() {
            if !Self::pop_oldest(&mut self.undo, &mut self.undo_bytes) {
                break;
            }
        }
        RecordOutcome::Recorded
    }

    /// True while an undo snapshot is available.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// True while a redo snapshot is available.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The snapshot an undo would restore, without changing either stack.
    pub fn peek_undo(&self) -> Option<&str> {
        self.undo.last().map(String::as_str)
    }

    /// The snapshot a redo would restore, without changing either stack.
    pub fn peek_redo(&self) -> Option<&str> {
        self.redo.last().map(String::as_str)
    }

    /// Consume the undo stack's top snapshot and push `current` onto redo.
    ///
    /// Empty undo is a no-op so misuse cannot corrupt the stacks. Callers
    /// only invoke this after the document edit succeeded and the target was
    /// cloned, which is why this cannot fail. If `current` alone exceeds
    /// [`MAX_HISTORY_BYTES`] it is not stored and the redo stack is cleared.
    pub fn commit_undo(&mut self, current: &str) {
        move_top_snapshot(
            &mut self.undo,
            &mut self.undo_bytes,
            &mut self.redo,
            &mut self.redo_bytes,
            current,
        );
    }

    /// Consume the redo stack's top snapshot and push `current` onto undo.
    ///
    /// Mirrors [`Self::commit_undo`]: empty redo is a no-op, and an
    /// oversized `current` clears the undo stack instead of storing it.
    pub fn commit_redo(&mut self, current: &str) {
        move_top_snapshot(
            &mut self.redo,
            &mut self.redo_bytes,
            &mut self.undo,
            &mut self.undo_bytes,
            current,
        );
    }

    /// Number of snapshots on the undo stack.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Number of snapshots on the redo stack.
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Combined UTF-8 byte length of all snapshots in both stacks.
    pub fn total_bytes(&self) -> usize {
        self.undo_bytes + self.redo_bytes
    }

    fn total_entries(&self) -> usize {
        self.undo.len() + self.redo.len()
    }

    fn exceeds_limits(&self) -> bool {
        self.total_entries() > MAX_HISTORY_ENTRIES || self.total_bytes() > MAX_HISTORY_BYTES
    }

    /// Remove the oldest snapshot (front) and keep cached bytes accurate.
    fn pop_oldest(stack: &mut Vec<String>, bytes: &mut usize) -> bool {
        if stack.is_empty() {
            return false;
        }
        let removed = stack.remove(0);
        *bytes -= removed.len();
        true
    }
}

/// Move the top of `original` into `reverse` while keeping the limits.
///
/// The just-pushed `current` is the newest snapshot and is kept; when the
/// combined limit is exceeded we first drop older reverse entries, then the
/// original stack's oldest entries. Either way the combined entry/byte
/// invariant holds when this returns. `original` being empty is a no-op.
fn move_top_snapshot(
    original: &mut Vec<String>,
    original_bytes: &mut usize,
    reverse: &mut Vec<String>,
    reverse_bytes: &mut usize,
    current: &str,
) {
    let Some(target) = original.pop() else {
        return;
    };
    *original_bytes -= target.len();

    // An oversized current is not stored and invalidates the reverse branch,
    // matching the oversized rule for record_change.
    if current.len() > MAX_HISTORY_BYTES {
        reverse.clear();
        *reverse_bytes = 0;
        return;
    }

    reverse.push(current.to_owned());
    *reverse_bytes += current.len();

    let exceeds =
        |original: &[String], reverse: &[String], original_bytes: usize, reverse_bytes: usize| {
            original.len() + reverse.len() > MAX_HISTORY_ENTRIES
                || original_bytes + reverse_bytes > MAX_HISTORY_BYTES
        };

    // Keep the newest snapshot; drop older reverse entries first.
    while reverse.len() > 1 && exceeds(original, reverse, *original_bytes, *reverse_bytes) {
        TextHistory::pop_oldest(reverse, reverse_bytes);
    }
    // Then fall back to the original stack's oldest end until within limits.
    while !original.is_empty() && exceeds(original, reverse, *original_bytes, *reverse_bytes) {
        TextHistory::pop_oldest(original, original_bytes);
    }
}
