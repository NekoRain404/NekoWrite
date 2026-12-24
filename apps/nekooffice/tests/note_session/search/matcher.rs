use nekooffice_app::note::{
    MAX_SEARCH_QUERY_SCALARS, MAX_SEARCH_RESULTS, MAX_SNIPPET_SCALARS, NoteKind, NoteSeed,
    NoteSession, SearchPosition, SearchTab, search_tabs,
};

fn tabs(items: &[(u64, &str, &str)]) -> Vec<SearchTab> {
    let mut session = NoteSession::new(NoteSeed::default());
    items
        .iter()
        .map(|(display, title, body)| SearchTab {
            open: session.new_note(NoteKind::Md).expect("tab"),
            display: *display,
            title: (*title).to_owned(),
            body: (*body).to_owned(),
        })
        .collect()
}

fn snippet(body: &str, query: &str) -> String {
    let one = tabs(&[(1, "T", body)]);
    let results = search_tabs(&one, query);
    assert_eq!(results.total, 1, "one match expected for {query:?}");
    results.hits[0].snippet.clone()
}

#[test]
fn empty_whitespace_and_trim_rules_are_exact() {
    let empty = search_tabs(&[], "needle");
    assert!(!empty.tabs_open);
    assert_eq!(empty.total, 0);
    assert!(empty.hits.is_empty());

    let one = tabs(&[(1, "Title", "needle body")]);
    for query in ["", "   ", "\t\n\r"] {
        let results = search_tabs(&one, query);
        assert!(results.tabs_open);
        assert_eq!(results.total, 0);
        assert!(results.hits.is_empty());
    }
    let trimmed = search_tabs(&one, "  needle  ");
    assert_eq!(trimmed.total, 1);
    assert_eq!(trimmed.hits[0].position, SearchPosition::Line(1));
}

#[test]
fn unicode_scalar_lowercase_matches_without_casefold_or_normalization() {
    for (body, query) in [
        ("Éclair", "é"),
        ("éclair", "É"),
        ("ΠΡΟΣ", "προσ"),
        ("Привет", "привет"),
        ("ΟΣ", "οσ"),
    ] {
        assert_eq!(
            search_tabs(&tabs(&[(1, "t", body)]), query).total,
            1,
            "{body}/{query}"
        );
    }
    for (body, query) in [
        ("Straße", "strasse"),
        ("Straße", "STRASSE"),
        ("ss", "ß"),
        ("İ", "i"),
        ("é", "e\u{301}"),
        ("e\u{301}", "é"),
        ("ς", "σ"),
    ] {
        assert_eq!(
            search_tabs(&tabs(&[(1, "t", body)]), query).total,
            0,
            "{body}/{query}"
        );
    }
    assert_eq!(search_tabs(&tabs(&[(1, "t", "İ")]), "İ").total, 1);
    assert_eq!(search_tabs(&tabs(&[(1, "t", "Straße")]), "straße").total, 1);
}

#[test]
fn title_first_body_nonoverlap_order_and_line_positions() {
    let results = search_tabs(&tabs(&[(1, "Alpha alpha", "alpha alpha")]), "alpha");
    assert_eq!(results.total, 3);
    assert_eq!(
        results
            .hits
            .iter()
            .map(|hit| hit.position)
            .collect::<Vec<_>>(),
        vec![
            SearchPosition::Title,
            SearchPosition::Line(1),
            SearchPosition::Line(1),
        ]
    );
    assert_eq!(results.hits[0].heading(), "#1 Alpha alpha");

    let overlap = search_tabs(&tabs(&[(1, "t", "aaaa")]), "aa");
    assert_eq!(overlap.total, 2);
    let lines = search_tabs(&tabs(&[(1, "t", "one\ntwo\nthree")]), "TWO");
    assert_eq!(lines.total, 1);
    assert_eq!(lines.hits[0].position, SearchPosition::Line(2));
    assert_eq!(lines.hits[0].position.label(), "Line 2");
    let crlf = search_tabs(&tabs(&[(1, "t", "one\r\ntwo\r\nthree")]), "three");
    assert_eq!(crlf.hits[0].position, SearchPosition::Line(3));
}

#[test]
fn tab_order_limit_total_and_query_truncation_are_exact() {
    let ordered = search_tabs(
        &tabs(&[(1, "first.md", "needle"), (2, "needle.mdx", "none")]),
        "needle",
    );
    assert_eq!(ordered.total, 2);
    assert_eq!(ordered.hits[0].display, 1);
    assert_eq!(ordered.hits[0].position, SearchPosition::Line(1));
    assert_eq!(ordered.hits[1].display, 2);
    assert_eq!(ordered.hits[1].position, SearchPosition::Title);

    let many = search_tabs(&tabs(&[(1, "t", &"x".repeat(120))]), "x");
    assert_eq!(many.total, 120);
    assert_eq!(many.hits.len(), MAX_SEARCH_RESULTS);

    assert_eq!(MAX_SEARCH_QUERY_SCALARS, 256);
    let long_body = "a".repeat(300);
    let over_query = format!("{}b", "a".repeat(257));
    let truncated = search_tabs(&tabs(&[(1, "t", &long_body)]), &over_query);
    assert_eq!(truncated.total, 1);
    assert_eq!(truncated.hits[0].snippet.chars().count(), 79);
}

#[test]
fn snippet_boundaries_use_scalars_and_exact_ellipsis_rules() {
    assert_eq!(MAX_SNIPPET_SCALARS, 80);
    let a78 = "a".repeat(78);
    assert_eq!(snippet(&a78, &a78), a78);
    let wrapped78 = format!("pre{a78}post");
    assert_eq!(snippet(&wrapped78, &a78), format!("…{a78}…"));

    let a79 = "a".repeat(79);
    assert_eq!(snippet(&a79, &a79), format!("{}…", "a".repeat(78)));
    let wrapped79 = format!("x{a79}y");
    assert_eq!(snippet(&wrapped79, &a79), format!("…{}…", "a".repeat(77)));

    let middle = format!("{}X{}", "a".repeat(100), "b".repeat(100));
    assert_eq!(
        snippet(&middle, "x"),
        format!("…{}X{}…", "a".repeat(38), "b".repeat(39))
    );
    assert_eq!(snippet(&middle, "x").chars().count(), 80);

    let multibyte_end = format!("{}x", "é".repeat(100));
    let text = snippet(&multibyte_end, "x");
    assert_eq!(text.chars().count(), 40);
    assert!(text.starts_with('…'));
    assert!(text.ends_with('x'));

    let start = format!("x{}", "b".repeat(100));
    let text = snippet(&start, "x");
    assert!(text.starts_with('x'));
    assert!(text.ends_with('…'));
    assert!(text.chars().count() <= 80);
    let end = format!("{}x", "b".repeat(100));
    let text = snippet(&end, "x");
    assert!(text.starts_with('…'));
    assert!(text.ends_with('x'));
    assert!(text.chars().count() <= 80);
}

#[test]
fn snippet_sanitizes_the_frozen_control_and_bidi_set_only() {
    let replaced = [
        '\u{0000}', '\u{0007}', '\n', '\t', '\u{2028}', '\u{2029}', '\u{061C}', '\u{200E}',
        '\u{200F}', '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}', '\u{00AD}', '\u{200B}',
        '\u{200D}', '\u{2060}', '\u{2065}', '\u{FEFF}',
    ];
    let mut body = String::from("x");
    for ch in replaced {
        body.push(ch);
    }
    body.push('y');
    let out = snippet(&body, "x");
    assert_eq!(out.chars().count(), body.chars().count());
    assert!(out.starts_with('x'));
    assert!(out.ends_with('y'));
    assert!(out.chars().all(|ch| !replaced.contains(&ch)));

    let kept = [
        '\u{0600}', '\u{0605}', '\u{06DD}', '\u{070F}', '\u{FFF9}', '\u{FFFB}',
    ];
    let mut body = String::from("x");
    for ch in kept {
        body.push(ch);
    }
    body.push('y');
    let out = snippet(&body, "x");
    for ch in kept {
        assert!(out.contains(ch), "U+{:04X} must stay", ch as u32);
    }
}

#[test]
fn note_session_search_snapshot_includes_md_mdx_tabs_in_order() {
    let mut session = NoteSession::new(NoteSeed::default());
    assert!(session.search_tabs().is_empty());
    let first = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(first).expect("mount");
    session
        .edit_from_editor(first, generation, None, "first body")
        .expect("edit");
    let second = session
        .open_source(NoteKind::Mdx, "two.mdx", "---\ntitle: x\n---\n\nsecond")
        .expect("mdx");
    let snapshot = session.search_tabs();
    assert_eq!(snapshot.len(), 2);
    assert_eq!(snapshot[0].open, first);
    assert_eq!(snapshot[0].display, 1);
    assert_eq!(snapshot[0].title, "Untitled MD");
    assert_eq!(snapshot[0].body, "first body");
    assert_eq!(snapshot[1].open, second);
    assert_eq!(snapshot[1].title, "two.mdx");
    assert_eq!(snapshot[1].body, "---\ntitle: x\n---\n\nsecond");
}

#[test]
fn large_ascii_and_unicode_documents_are_bounded_and_correct() {
    use std::time::{Duration, Instant};

    // 1 MiB ASCII document with 524,288 non-overlapping matches and a tail match.
    let mut ascii = "ab".repeat(512 * 1024);
    ascii.push_str("Needle");
    let started = Instant::now();
    let ascii_tabs = tabs(&[(1, "T", &ascii)]);
    let many = search_tabs(&ascii_tabs, "AB");
    assert_eq!(many.total, 512 * 1024);
    assert_eq!(many.hits.len(), MAX_SEARCH_RESULTS);
    assert_eq!(many.hits[0].position, SearchPosition::Line(1));
    assert_eq!(many.hits[0].snippet.chars().count(), 41);
    assert!(many.hits[0].snippet.starts_with("ab"));
    let tail = search_tabs(&ascii_tabs, "NEEDLE");
    assert_eq!(tail.total, 1);
    assert_eq!(tail.hits[0].position, SearchPosition::Line(1));
    assert!(tail.hits[0].snippet.starts_with('…'));
    assert!(tail.hits[0].snippet.ends_with("Needle"));
    assert!(tail.hits[0].snippet.chars().count() <= MAX_SNIPPET_SCALARS);
    let ascii_elapsed = started.elapsed();

    // 1 MB UTF-8 document of non-ASCII scalars plus scalar-aligned İ/i checks.
    let mut unicode = "É".repeat(500_000);
    unicode.push_str(" needle ");
    unicode.push_str(&"İ".repeat(1000));
    let started = Instant::now();
    let unicode_tabs = tabs(&[(1, "T", &unicode)]);
    let accented = search_tabs(&unicode_tabs, "é");
    assert_eq!(accented.total, 500_000);
    assert_eq!(accented.hits.len(), MAX_SEARCH_RESULTS);
    assert_eq!(accented.hits[0].position, SearchPosition::Line(1));
    let middle = search_tabs(&unicode_tabs, "needle");
    assert_eq!(middle.total, 1);
    assert_eq!(middle.hits[0].position, SearchPosition::Line(1));
    assert!(middle.hits[0].snippet.contains(" needle "));
    assert!(middle.hits[0].snippet.chars().count() <= MAX_SNIPPET_SCALARS);
    let dotted = search_tabs(&unicode_tabs, "İ");
    assert_eq!(dotted.total, 1000);
    // İ lowercases to i + U+0307, so plain `i` must not match it.
    assert_eq!(search_tabs(&unicode_tabs, "i").total, 0);
    let unicode_elapsed = started.elapsed();

    assert!(
        ascii_elapsed < Duration::from_secs(20),
        "large ASCII search took {ascii_elapsed:?}"
    );
    assert!(
        unicode_elapsed < Duration::from_secs(20),
        "large Unicode search took {unicode_elapsed:?}"
    );
}
