//! Behavior tests for the in-memory note undo/redo history (NKO-101/103).
//!
//! Each tab owns one `TextHistory`: it stores body snapshots only, enforces
//! the combined two-stack entry/byte limits, and never exposes body text
//! through `Debug` or read-only accessors.

use nekooffice_note::{MAX_HISTORY_BYTES, MAX_HISTORY_ENTRIES, RecordOutcome, TextHistory};

// --- Recording and stack clearing -------------------------------------------

#[test]
fn history_record_change_pushes_before_and_clears_redo() {
    let mut history = TextHistory::default();
    assert!(!history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.peek_undo(), None);
    assert_eq!(history.peek_redo(), None);
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.total_bytes(), 0);

    assert_eq!(
        history.record_change("alpha", "beta"),
        RecordOutcome::Recorded
    );
    assert!(history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.peek_undo(), Some("alpha"));
    assert_eq!(history.total_bytes(), 5);

    assert_eq!(
        history.record_change("beta", "gamma"),
        RecordOutcome::Recorded
    );
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.peek_undo(), Some("beta"));
    assert_eq!(history.total_bytes(), 9);

    history.commit_undo("gamma");
    assert!(history.can_redo());
    assert_eq!(history.peek_redo(), Some("gamma"));
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.redo_len(), 1);

    // A fresh accepted edit after undo pushes the previous value and drops
    // the whole redo branch.
    assert_eq!(
        history.record_change("beta", "delta"),
        RecordOutcome::Recorded
    );
    assert!(!history.can_redo());
    assert_eq!(history.peek_redo(), None);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.peek_undo(), Some("beta"));
    assert_eq!(history.total_bytes(), 5 + 4);
}

#[test]
fn history_record_change_after_undo_back_to_old_value_is_still_recorded() {
    let mut history = TextHistory::default();
    assert_eq!(history.record_change("a", "b"), RecordOutcome::Recorded);

    history.commit_undo("b");
    assert!(!history.can_undo());
    assert_eq!(history.peek_undo(), None);
    assert_eq!(history.peek_redo(), Some("b"));

    // The new edit returns to the value that existed before undo; it is a
    // real accepted edit, not a no-op, and it clears the redo branch.
    assert_eq!(history.record_change("a", "b"), RecordOutcome::Recorded);
    assert_eq!(history.peek_undo(), Some("a"));
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.total_bytes(), 1);
}

#[test]
fn history_record_change_identical_content_is_unchanged_and_keeps_stacks() {
    let mut fresh = TextHistory::default();
    assert_eq!(
        fresh.record_change("same", "same"),
        RecordOutcome::Unchanged
    );
    assert!(!fresh.can_undo());
    assert!(!fresh.can_redo());
    assert_eq!(fresh.total_bytes(), 0);

    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.commit_undo("b");
    let before = history.clone();

    assert_eq!(history.record_change("b", "b"), RecordOutcome::Unchanged);
    assert_eq!(history, before);

    // Equality wins over the oversized path: an unchanged oversized pair is
    // not recorded and does not clear existing history.
    let huge_equal = "x".repeat(MAX_HISTORY_BYTES + 1);
    assert_eq!(
        history.record_change(&huge_equal, &huge_equal),
        RecordOutcome::Unchanged
    );
    assert_eq!(history, before);
}

#[test]
fn history_peek_does_not_modify_stacks() {
    let mut history = TextHistory::default();
    history.record_change("one", "two");
    history.record_change("two", "three");
    history.commit_undo("three");

    let snapshot = history.clone();
    for _ in 0..3 {
        assert_eq!(history.peek_undo(), Some("one"));
        assert_eq!(history.peek_redo(), Some("three"));
        assert!(history.can_undo());
        assert!(history.can_redo());
        assert_eq!(history, snapshot);
    }
}

// --- Entry and byte limits --------------------------------------------------

#[test]
fn history_entry_limit_drops_oldest_snapshot_at_65th_record() {
    let mut history = TextHistory::default();
    for index in 0..MAX_HISTORY_ENTRIES {
        let before = format!("{index:04}");
        let after = format!("{:04}", index + 1);
        assert_eq!(
            history.record_change(&before, &after),
            RecordOutcome::Recorded
        );
    }
    assert_eq!(history.undo_len(), MAX_HISTORY_ENTRIES);
    assert_eq!(history.total_bytes(), MAX_HISTORY_ENTRIES * 4);
    assert_eq!(history.peek_undo(), Some("0063"));

    let before = format!("{:04}", MAX_HISTORY_ENTRIES);
    let after = format!("{:04}", MAX_HISTORY_ENTRIES + 1);
    assert_eq!(
        history.record_change(&before, &after),
        RecordOutcome::Recorded
    );
    assert_eq!(history.undo_len(), MAX_HISTORY_ENTRIES);
    assert_eq!(history.total_bytes(), MAX_HISTORY_ENTRIES * 4);
    assert_eq!(history.peek_undo(), Some("0064"));

    // Draining shows the oldest "0000" was dropped and "0001" is now oldest.
    let mut current = after;
    let mut seen = Vec::new();
    while let Some(target) = history.peek_undo() {
        let target = target.to_owned();
        seen.push(target.clone());
        history.commit_undo(&current);
        current = target;
    }
    assert_eq!(seen.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(seen.first().map(String::as_str), Some("0064"));
    assert_eq!(seen.last().map(String::as_str), Some("0001"));
    assert!(!seen.iter().any(|entry| entry == "0000"));
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), MAX_HISTORY_ENTRIES);
    assert_eq!(history.total_bytes(), MAX_HISTORY_ENTRIES * 4);
}

#[test]
fn history_before_at_exact_byte_limit_is_recorded_and_next_push_trims_it() {
    let mut history = TextHistory::default();
    let exact = "a".repeat(MAX_HISTORY_BYTES);
    assert_eq!(
        history.record_change(&exact, "after"),
        RecordOutcome::Recorded
    );
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.total_bytes(), MAX_HISTORY_BYTES);
    assert_eq!(history.peek_undo(), Some(exact.as_str()));

    // One more byte pushes the total over the limit, so the oldest (the exact
    // 8 MiB snapshot) is dropped and the newest snapshot remains.
    assert_eq!(history.record_change("b", "c"), RecordOutcome::Recorded);
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.peek_undo(), Some("b"));
    assert_eq!(history.total_bytes(), 1);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
}

#[test]
fn history_before_over_byte_limit_clears_both_stacks_and_later_edits_record_again() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.commit_undo("c");
    assert!(history.can_undo());
    assert!(history.can_redo());

    let oversized = "z".repeat(MAX_HISTORY_BYTES + 1);
    assert_eq!(
        history.record_change(&oversized, "after"),
        RecordOutcome::ClearedOversized
    );
    assert!(!history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.total_bytes(), 0);

    // Oversized clearing is not a persistent disabled state.
    assert_eq!(
        history.record_change("small", "after"),
        RecordOutcome::Recorded
    );
    assert_eq!(history.peek_undo(), Some("small"));
    assert_eq!(history.total_bytes(), 5);
}

#[test]
fn history_cumulative_bytes_over_limit_drops_oldest_undo_entry() {
    let first = "a".repeat(3_000_000);
    let second = "b".repeat(3_000_000);
    let third = "c".repeat(3_000_000);
    let mut history = TextHistory::default();

    assert_eq!(
        history.record_change(&first, "after"),
        RecordOutcome::Recorded
    );
    assert_eq!(
        history.record_change(&second, "after"),
        RecordOutcome::Recorded
    );
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.total_bytes(), 6_000_000);

    assert_eq!(
        history.record_change(&third, "after"),
        RecordOutcome::Recorded
    );
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.total_bytes(), 6_000_000);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
    assert_eq!(history.peek_undo(), Some(third.as_str()));

    history.commit_undo("after");
    assert_eq!(history.peek_undo(), Some(second.as_str()));
    history.commit_undo("after");
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.peek_undo(), None);
}

#[test]
fn history_byte_accounting_counts_utf8_bytes_not_characters() {
    let mut history = TextHistory::default();
    assert_eq!(history.record_change("中文", "x"), RecordOutcome::Recorded);
    assert_eq!(history.total_bytes(), 6);
    assert_eq!(history.peek_undo(), Some("中文"));

    history.commit_undo("x");
    assert_eq!(history.peek_redo(), Some("x"));
    history.commit_redo("中文");
    assert_eq!(history.peek_undo(), Some("中文"));
    assert_eq!(history.total_bytes(), 6);
}

// --- commit_undo / commit_redo ----------------------------------------------

#[test]
fn history_commit_undo_and_redo_move_snapshots_between_stacks() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    assert_eq!(history.peek_undo(), Some("b"));

    history.commit_undo("c");
    assert_eq!(history.peek_undo(), Some("a"));
    assert_eq!(history.peek_redo(), Some("c"));
    assert_eq!(history.total_bytes(), 2);

    history.commit_undo("b");
    assert!(!history.can_undo());
    assert_eq!(history.peek_undo(), None);
    assert_eq!(history.peek_redo(), Some("b"));
    assert_eq!(history.total_bytes(), 2);

    history.commit_redo("a");
    assert_eq!(history.peek_undo(), Some("a"));
    assert_eq!(history.peek_redo(), Some("c"));
    assert_eq!(history.total_bytes(), 2);

    history.commit_redo("b");
    assert!(!history.can_redo());
    assert_eq!(history.peek_redo(), None);
    assert_eq!(history.peek_undo(), Some("b"));
    assert_eq!(history.total_bytes(), 2);
}

#[test]
fn history_commit_on_empty_stack_is_a_no_op() {
    let mut empty = TextHistory::default();
    empty.commit_undo("anything");
    empty.commit_redo("anything");
    assert_eq!(empty, TextHistory::default());

    let mut only_undo = TextHistory::default();
    only_undo.record_change("a", "b");
    let before = only_undo.clone();
    only_undo.commit_redo("attempted redo on empty redo");
    assert_eq!(only_undo, before);

    let mut only_redo = TextHistory::default();
    only_redo.record_change("a", "b");
    only_redo.commit_undo("b");
    let before = only_redo.clone();
    only_redo.commit_undo("attempted undo on empty undo");
    assert_eq!(only_redo, before);
}

#[test]
fn history_commit_undo_with_oversized_current_clears_redo_without_pushing() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.commit_undo("c");
    assert!(history.can_undo());
    assert!(history.can_redo());

    let oversized = "q".repeat(MAX_HISTORY_BYTES + 1);
    history.commit_undo(&oversized);
    assert!(!history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.total_bytes(), 0);
}

#[test]
fn history_commit_redo_with_oversized_current_clears_undo_without_pushing() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.record_change("c", "d");
    history.commit_undo("d");
    assert!(history.can_undo());
    assert!(history.can_redo());

    let oversized = "q".repeat(MAX_HISTORY_BYTES + 1);
    history.commit_redo(&oversized);
    assert!(!history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.total_bytes(), 0);
}

#[test]
fn history_commit_undo_with_oversized_current_keeps_remaining_undo_entries() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.record_change("c", "d");
    history.record_change("d", "e");
    history.commit_undo("e");
    assert_eq!(history.undo_len(), 3);
    assert_eq!(history.peek_undo(), Some("c"));
    assert_eq!(history.peek_redo(), Some("e"));

    let oversized = "q".repeat(MAX_HISTORY_BYTES + 1);
    history.commit_undo(&oversized);

    // Popping the target left two older undo snapshots; an oversized current
    // clears only the reverse (redo) stack and never the original undo stack.
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.peek_undo(), Some("b"));
    assert!(history.can_undo());
    assert!(!history.can_redo());
    assert_eq!(history.total_bytes(), 2);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
    assert!(history.undo_len() + history.redo_len() <= MAX_HISTORY_ENTRIES);
}

#[test]
fn history_commit_redo_with_oversized_current_keeps_remaining_redo_entries() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.record_change("c", "d");
    history.record_change("d", "e");
    history.record_change("e", "f");
    history.commit_undo("f");
    history.commit_undo("e");
    history.commit_undo("d");
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.redo_len(), 3);
    assert_eq!(history.peek_redo(), Some("d"));

    let oversized = "q".repeat(MAX_HISTORY_BYTES + 1);
    history.commit_redo(&oversized);

    // Popping the target left two older redo snapshots; an oversized current
    // clears only the reverse (undo) stack and never the original redo stack.
    assert_eq!(history.redo_len(), 2);
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.peek_redo(), Some("e"));
    assert!(history.can_redo());
    assert!(!history.can_undo());
    assert_eq!(history.total_bytes(), 2);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
    assert!(history.undo_len() + history.redo_len() <= MAX_HISTORY_ENTRIES);
}

#[test]
fn history_commit_undo_trims_reverse_oldest_then_original_oldest_to_keep_limit() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.record_change("c", "d");
    history.record_change("d", "e");
    history.commit_undo("e");
    history.commit_undo("d");
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.redo_len(), 2);
    assert_eq!(history.peek_redo(), Some("d"));

    let large = "L".repeat(MAX_HISTORY_BYTES);
    history.commit_undo(&large);

    // The pushed current is the newest snapshot and is kept. Older reverse
    // entries "e" and "d" are dropped first, then original oldest "a".
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), 1);
    assert_eq!(history.peek_redo(), Some(large.as_str()));
    assert_eq!(history.total_bytes(), MAX_HISTORY_BYTES);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
}

#[test]
fn history_commit_redo_trims_reverse_oldest_then_original_oldest_to_keep_limit() {
    let mut history = TextHistory::default();
    history.record_change("a", "b");
    history.record_change("b", "c");
    history.record_change("c", "d");
    history.commit_undo("d");
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.redo_len(), 1);

    let large = "R".repeat(MAX_HISTORY_BYTES);
    history.commit_redo(&large);

    // For redo, the reverse stack is undo: "a" then "b" are dropped while the
    // newly pushed current stays and the limit holds.
    assert_eq!(history.redo_len(), 0);
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.peek_undo(), Some(large.as_str()));
    assert_eq!(history.total_bytes(), MAX_HISTORY_BYTES);
    assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
}

#[test]
fn history_combined_entry_count_never_exceeds_limit_across_commit_cycles() {
    let mut history = TextHistory::default();
    for index in 0..MAX_HISTORY_ENTRIES {
        let before = format!("{index:04}");
        let after = format!("{:04}", index + 1);
        history.record_change(&before, &after);
    }
    let mut current = format!("{:04}", MAX_HISTORY_ENTRIES);
    for _ in 0..MAX_HISTORY_ENTRIES {
        let target = history.peek_undo().expect("undo available").to_owned();
        history.commit_undo(&current);
        current = target;
        assert!(
            history.undo_len() + history.redo_len() <= MAX_HISTORY_ENTRIES,
            "combined entries must stay within limit"
        );
        assert!(history.total_bytes() <= MAX_HISTORY_BYTES);
    }
    assert_eq!(history.undo_len(), 0);
    assert_eq!(history.redo_len(), MAX_HISTORY_ENTRIES);
}

// --- Debug safety and derived traits ----------------------------------------

#[test]
fn history_debug_output_shows_only_counts_and_bytes_not_body_text() {
    let mut history = TextHistory::default();
    let undo_secret = "SECRET-UNDO-BODY-9f3a7c11";
    let redo_secret = "SECRET-REDO-BODY-2d1e8b44";
    history.record_change(undo_secret, "SECRET-MIDDLE-BODY-5a6f");
    history.record_change("SECRET-MIDDLE-BODY-5a6f", redo_secret);
    history.commit_undo(redo_secret);

    assert_eq!(history.peek_undo(), Some(undo_secret));
    assert_eq!(history.peek_redo(), Some(redo_secret));

    let debug = format!("{history:?}");
    assert!(debug.contains("TextHistory"));
    assert!(debug.contains("entries"));
    assert!(debug.contains("bytes"));
    assert!(!debug.contains("SECRET"));
    assert!(!debug.contains("UNDO-BODY"));
    assert!(!debug.contains("MIDDLE-BODY"));
    assert!(!debug.contains("REDO-BODY"));
}

#[test]
fn history_default_clone_and_equality_reflect_stack_state() {
    let mut history = TextHistory::default();
    assert_eq!(history, TextHistory::default());
    history.record_change("a", "b");
    let cloned = history.clone();
    assert_eq!(history, cloned);
    history.record_change("b", "c");
    assert_ne!(history, cloned);
    assert_eq!(cloned.undo_len(), 1);
    assert_eq!(cloned.peek_undo(), Some("a"));
}
