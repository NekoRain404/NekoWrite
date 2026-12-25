use nekooffice_tex::{EditOutcome, TexSource};

fn canonical(bytes: &[u8], bom: bool) -> String {
    let text = std::str::from_utf8(bytes).unwrap();
    let body = if bom { &text[3..] } else { text };
    let mut view = String::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            view.push('\n');
        } else {
            view.push(ch);
        }
    }
    view
}

fn generated_edit(seed: u64, view: &str) -> String {
    let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut chars: Vec<char> = view.chars().collect();
    let start = (next() as usize) % (chars.len() + 1);
    let delete = (next() as usize) % (chars.len() - start + 1);
    chars.drain(start..start + delete);
    let pool = ['a', '文', 'é', '\n', '\\', '{', '}', '\u{301}'];
    let insert_len = (next() as usize) % 6;
    for _ in 0..insert_len {
        let at = (start + (next() as usize % 2)).min(chars.len());
        chars.insert(at, pool[(next() as usize) % pool.len()]);
    }
    chars.into_iter().collect()
}

#[test]
fn generated_edits_keep_canonical_view_and_conservative_limits() {
    let fixtures: &[&[u8]] = &[
        b"",
        b"\xEF\xBB\xBF",
        b"a\r\nb",
        b"a\nb\r\nc\rd",
        b"a\rb\nc",
        b"a\r\n\r\nb\r",
        "x\ny\n文\\cmd{é}\u{301}".as_bytes(),
    ];
    for (fixture_index, fixture) in fixtures.iter().enumerate() {
        let bom = fixture.starts_with(b"\xEF\xBB\xBF");
        let mut source = TexSource::from_bytes(fixture).unwrap();
        for step in 0..120u64 {
            let next = generated_edit(fixture_index as u64 * 1000 + step, source.view());
            if let Ok(outcome) = source.apply_view_change(&next) {
                let expected = canonical(source.bytes(), bom);
                assert_eq!(source.view(), expected, "seed {fixture_index}/{step}");
                assert!(!source.view().contains('\r'));
                assert_eq!(bom, source.bytes().starts_with(b"\xEF\xBB\xBF"));
                if outcome == EditOutcome::Changed {
                    assert_eq!(source.view(), next);
                }
            }
        }
    }
}

#[test]
fn untouched_prefix_suffix_bytes_and_unknown_commands_are_preserved() {
    let mut source = TexSource::from_bytes(b"\xEF\xBB\xBFpre\r\n\\unknown[1]{x}\r\npost").unwrap();
    source
        .apply_view_change("pre\n\\unknown[1]{X}\npost")
        .unwrap();
    assert_eq!(
        source.bytes(),
        b"\xEF\xBB\xBFpre\r\n\\unknown[1]{X}\r\npost"
    );
}

#[test]
fn two_refusals_are_atomic() {
    let mut source = TexSource::new_blank();
    source.apply_view_change("ok\n").unwrap();
    let before = source.bytes().to_vec();
    let can_undo = source.can_undo();
    assert!(source.apply_view_change("nul\0").is_err());
    assert_eq!(source.bytes(), before);
    assert_eq!(source.can_undo(), can_undo);
    let oversized = "a".repeat(nekooffice_tex::MAX_VIEW_SCALARS + 1);
    assert!(source.apply_view_change(&oversized).is_err());
    assert_eq!(source.bytes(), before);
    assert_eq!(
        source.apply_view_change("ok\r\n").unwrap(),
        EditOutcome::Unchanged
    );
    assert_eq!(source.bytes(), before);
}

#[test]
fn crlf_across_piece_boundaries_keeps_view_equal_to_assembled_bytes() {
    let initial = b"a\rb\nc";
    let mut source = TexSource::from_bytes(initial).unwrap();
    let steps = ["a\nX\nb\nc", "aX\nb\nc", "aX\n\nb\nc"];
    let mut history = vec![(initial.to_vec(), source.view().to_owned())];
    for next in steps {
        assert_eq!(
            source.apply_view_change(next).unwrap(),
            EditOutcome::Changed
        );
        assert_eq!(
            source.view(),
            canonical(source.bytes(), false),
            "view must equal assembled canonical bytes after {next:?}"
        );
        assert!(!source.view().contains('\r'));
        history.push((source.bytes().to_vec(), source.view().to_owned()));
    }
    assert_eq!(source.bytes(), b"aX\r\rb\nc");
    assert_eq!(source.view(), "aX\n\nb\nc");

    // Subsequent edits must map both logical newlines (including the one
    // crossing the inserted/original piece boundary) to exact source bytes.
    assert_eq!(
        source.apply_view_change("aX\nY\nb\nc").unwrap(),
        EditOutcome::Changed
    );
    assert_eq!(source.view(), canonical(source.bytes(), false));
    assert_eq!(source.bytes(), b"aX\rY\rb\nc");
    history.push((source.bytes().to_vec(), source.view().to_owned()));

    for (bytes, view) in history.iter().rev().skip(1) {
        assert!(source.undo());
        assert_eq!(source.bytes(), bytes.as_slice());
        assert_eq!(source.view(), view.as_str());
        assert_eq!(source.view(), canonical(source.bytes(), false));
    }
    for (bytes, view) in history.iter().skip(1) {
        assert!(source.redo());
        assert_eq!(source.bytes(), bytes.as_slice());
        assert_eq!(source.view(), view.as_str());
        assert_eq!(source.view(), canonical(source.bytes(), false));
    }
}

#[test]
fn deletion_between_cr_and_lf_preserves_two_logical_newlines() {
    for (initial, target, expected_bytes, follow_up, followed_bytes) in [
        (
            b"a\rb\nc".as_slice(),
            "a\n\nc",
            b"a\r\r\nc".as_slice(),
            "a\nX\n\nc",
            b"a\rX\r\r\nc".as_slice(),
        ),
        (
            b"a\rX\nb".as_slice(),
            "a\n\nb",
            b"a\r\r\nb".as_slice(),
            "a\nX\n\nb",
            b"a\rX\r\r\nb".as_slice(),
        ),
    ] {
        let mut source = TexSource::from_bytes(initial).unwrap();
        assert_eq!(source.view(), canonical(initial, false));
        assert_eq!(
            source.apply_view_change(target).unwrap(),
            EditOutcome::Changed
        );
        assert_eq!(source.view(), target);
        assert_eq!(source.view(), canonical(source.bytes(), false));
        assert_eq!(source.bytes(), expected_bytes);

        assert!(source.undo());
        assert_eq!(source.bytes(), initial);
        assert_eq!(source.view(), canonical(source.bytes(), false));
        assert!(source.redo());
        assert_eq!(source.bytes(), expected_bytes);
        assert_eq!(source.view(), canonical(source.bytes(), false));

        // Mapping after the synthetic boundary terminator must still locate
        // both newlines for a following insertion.
        assert_eq!(
            source.apply_view_change(follow_up).unwrap(),
            EditOutcome::Changed
        );
        assert_eq!(source.view(), canonical(source.bytes(), false));
        assert_eq!(source.bytes(), followed_bytes);
        assert!(source.undo());
        assert_eq!(source.bytes(), expected_bytes);
    }
}

#[test]
fn deleting_each_scalar_of_short_mixed_sources_keeps_view_canonical() {
    for initial in [
        b"a\rb\nc".as_slice(),
        b"a\rX\nb".as_slice(),
        b"a\r\nb\rc".as_slice(),
        "a\r文\n\u{301}b".as_bytes(),
    ] {
        let base = TexSource::from_bytes(initial).unwrap();
        let scalars: Vec<char> = base.view().chars().collect();
        for remove in 0..scalars.len() {
            let target: String = scalars
                .iter()
                .enumerate()
                .filter_map(|(index, ch)| (index != remove).then_some(*ch))
                .collect();
            let mut source = TexSource::from_bytes(initial).unwrap();
            source.apply_view_change(&target).unwrap();
            assert_eq!(
                source.view(),
                canonical(source.bytes(), false),
                "{initial:?} remove {remove}"
            );
            assert!(source.undo());
            assert_eq!(source.bytes(), initial);
            assert!(source.redo());
            assert_eq!(source.view(), canonical(source.bytes(), false));
        }
    }
}
