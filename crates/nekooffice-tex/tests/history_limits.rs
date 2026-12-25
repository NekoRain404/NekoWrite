use nekooffice_tex::TexSource;

#[test]
fn undo_redo_restore_exact_bytes_including_mixed_endings_and_bom() {
    let initial = b"\xEF\xBB\xBFa\r\nb\rc\nd";
    let mut source = TexSource::from_bytes(initial).unwrap();
    source.apply_view_change("a\r\nB\rc\nd").unwrap();
    let first = source.bytes().to_vec();
    source.apply_view_change("a\nB\nc\nd\nmore").unwrap();
    let second = source.bytes().to_vec();
    assert!(source.undo());
    assert_eq!(source.bytes(), first);
    assert!(source.undo());
    assert_eq!(source.bytes(), initial);
    assert!(!source.undo());
    assert!(source.redo());
    assert_eq!(source.bytes(), first);
    assert!(source.redo());
    assert_eq!(source.bytes(), second);
    assert!(!source.redo());
}

#[test]
fn new_edit_clears_redo_branch() {
    let mut source = TexSource::new_blank();
    source.apply_view_change("one").unwrap();
    source.apply_view_change("two").unwrap();
    assert!(source.undo());
    assert!(source.can_redo());
    source.apply_view_change("three").unwrap();
    assert!(!source.can_redo());
    assert_eq!(source.bytes(), b"three");
}

#[test]
fn retained_history_is_bounded_by_entry_budget_without_approximation() {
    let mut source = TexSource::new_blank();
    for index in 0..300u64 {
        source.apply_view_change(&format!("value-{index}")).unwrap();
    }
    let mut moves = 0usize;
    let mut expected = source.bytes().to_vec();
    let mut prior = Vec::new();
    while source.undo() {
        prior.push(expected);
        expected = source.bytes().to_vec();
        moves += 1;
    }
    assert_eq!(moves, nekooffice_tex::MAX_UNDO_ENTRIES);
    assert_eq!(source.bytes(), b"value-43");
    let mut redo = 0usize;
    while source.redo() {
        let _ = expected;
        expected = source.bytes().to_vec();
        assert_eq!(expected, prior[moves - 1 - redo]);
        redo += 1;
    }
    assert_eq!(redo, moves);
    assert_eq!(source.bytes(), b"value-299");
    assert!(!source.can_redo());
}

#[test]
fn both_stacks_share_the_byte_budget_and_undo_stays_exact() {
    let mut source = TexSource::new_blank();
    let count = nekooffice_tex::MAX_SOURCE_BYTES / 3;
    let chunks = ["文", "字", "漢", "語", "書", "紙"];
    for chunk in chunks {
        source.apply_view_change(&chunk.repeat(count)).unwrap();
    }
    let mut moves = 0;
    while source.undo() {
        moves += 1;
    }
    assert_eq!(
        moves, 4,
        "five large snapshots exceed the shared byte budget"
    );
    assert_eq!(source.bytes(), "字".repeat(count).as_bytes());
    let mut redo = 0;
    while source.redo() {
        redo += 1;
    }
    assert_eq!(redo, 4);
    assert_eq!(source.bytes(), "紙".repeat(count).as_bytes());
    assert!(!source.can_redo());
}
