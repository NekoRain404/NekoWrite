use nekooffice_tex::{OutlineKind, outline};

fn kinds(outline: &nekooffice_tex::TexOutline) -> Vec<OutlineKind> {
    outline.entries.iter().map(|entry| entry.kind).collect()
}

fn labels(outline: &nekooffice_tex::TexOutline) -> Vec<&str> {
    outline
        .entries
        .iter()
        .map(|entry| entry.label.as_str())
        .collect()
}

#[test]
fn empty_and_unstructured_views_have_no_entries() {
    for view in [
        "",
        "plain text with no commands",
        "\\unknown{value}",
        "\\includegraphics{fig.png}",
        "\\includeonly{a,b}",
        "\\partial{not a part}",
        "\\sections{not a section}",
        "\\Section{case sensitive}",
    ] {
        let outline = outline(view);
        assert!(outline.entries.is_empty(), "{view:?}");
        assert!(!outline.truncated, "{view:?}");
    }
}

#[test]
fn recognizes_all_commands_in_order_with_depths_and_utf16_starts() {
    let view = "\\part{P}\n\\chapter{C}\n\\section{S}\n\\subsection{SS}\n\\subsubsection{SSS}\n\\input{ch/a}\n\\include{ch/b}";
    let result = outline(view);
    assert_eq!(
        kinds(&result),
        vec![
            OutlineKind::Part,
            OutlineKind::Chapter,
            OutlineKind::Section,
            OutlineKind::Subsection,
            OutlineKind::Subsubsection,
            OutlineKind::Input,
            OutlineKind::Include,
        ]
    );
    assert_eq!(
        result
            .entries
            .iter()
            .map(|entry| entry.kind.depth())
            .collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 4, 2, 2]
    );
    assert_eq!(
        labels(&result),
        vec![
            "\\part{P}",
            "\\chapter{C}",
            "\\section{S}",
            "\\subsection{SS}",
            "\\subsubsection{SSS}",
            "\\input{ch/a}",
            "\\include{ch/b}",
        ]
    );
    let expected = [0u32, 9, 21, 33, 49, 69, 82];
    assert_eq!(
        result
            .entries
            .iter()
            .map(|entry| entry.start_utf16)
            .collect::<Vec<_>>(),
        expected
    );
    assert!(!result.truncated);
}

#[test]
fn star_short_title_and_whitespace_variants_keep_full_source_label() {
    let view = concat!(
        "\\section*{A}\n",
        "\\section [Short] {Long}\n",
        "\\chapter \t*\n[O\np]  {Q}\n",
        "\\input{chapters/a}\n",
        "\\input {chapters/a}\n",
        "\\input\t{chapters/a}\n",
        "\\include\n{chapters/b}\n",
        "\\subsection[see [n] {brace}]{body}"
    );
    let result = outline(view);
    assert_eq!(
        labels(&result),
        vec![
            "\\section*{A}",
            "\\section [Short] {Long}",
            "\\chapter * [O p] {Q}",
            "\\input{chapters/a}",
            "\\input {chapters/a}",
            "\\input {chapters/a}",
            "\\include {chapters/b}",
            "\\subsection[see [n] {brace}]{body}",
        ]
    );
    assert_eq!(result.entries[2].start_utf16, 37);
    assert_eq!(result.entries[7].kind, OutlineKind::Subsection);
}

#[test]
fn nested_braces_brackets_and_escapes_balance_across_lines() {
    let view = "\\section[see [inner] {b\\}r}]{\n  long {nested} \\{escaped\\}\n}tail";
    let result = outline(view);
    assert_eq!(
        labels(&result),
        vec!["\\section[see [inner] {b\\}r}]{ long {nested} \\{escaped\\} }"]
    );
    assert_eq!(result.entries[0].start_utf16, 0);
    assert_eq!(result.entries[0].kind, OutlineKind::Section);
}

#[test]
fn comments_and_control_symbols_do_not_create_entries() {
    let view = concat!(
        "% \\section{hidden}\n",
        "\\\\section{escaped backslash}\n",
        "text % \\section{hidden comment}\n",
        "\\% \\section{after escaped percent}\n",
        "\\section{visible}\n",
        "\\section{A\\%B}\n",
        "\\section{A%invalid\n}\n",
        "\\section{ok}\n"
    );
    let result = outline(view);
    assert_eq!(
        labels(&result),
        vec![
            "\\section{after escaped percent}",
            "\\section{visible}",
            "\\section{A\\%B}",
            "\\section{ok}",
        ]
    );
}

#[test]
fn invalid_candidates_resume_after_the_control_word_and_keep_later_entries() {
    let view = concat!(
        "\\section\n",
        "\\section*\n",
        "\\section**{double}\n",
        "\\section[unclosed \\subsection{Inner}\n",
        "\\section{unclosed\n",
        "\\section[closed]missing-brace\n",
        "\\input\n",
        "\\include{ok}\n"
    );
    let result = outline(view);
    assert_eq!(
        labels(&result),
        vec!["\\subsection{Inner}", "\\include{ok}"]
    );
}

#[test]
fn unicode_whitespace_folds_and_label_truncates_at_200_scalars() {
    let folded = outline("\\section{A\u{00a0}\u{2003}\t\nB}");
    assert_eq!(labels(&folded), vec!["\\section{A B}"]);

    let exact = format!("\\section{{{}}}", "文".repeat(190));
    assert_eq!(exact.chars().count(), 200);
    let exact_outline = outline(&exact);
    assert_eq!(exact_outline.entries[0].label, exact);

    let over = format!("\\section{{{}}}", "文".repeat(191));
    let over_outline = outline(&over);
    let label: Vec<char> = over_outline.entries[0].label.chars().collect();
    assert_eq!(label.len(), 200);
    assert_eq!(label[199], '…');
    assert_eq!(
        label[..199].iter().collect::<String>(),
        exact.chars().take(199).collect::<String>()
    );
}

#[test]
fn entry_limit_is_exactly_512_before_truncation() {
    let twelve: String = (0..512).map(|i| format!("\\section{{s{i}}}\n")).collect();
    let result = outline(&twelve);
    assert_eq!(result.entries.len(), 512);
    assert!(!result.truncated);

    let thirteen = format!("{twelve}\\section{{extra}}\n");
    let truncated = outline(&thirteen);
    assert_eq!(truncated.entries.len(), 512);
    assert!(truncated.truncated);

    let with_invalid = format!("{twelve}\\section[unclosed\n");
    let not_truncated = outline(&with_invalid);
    assert_eq!(not_truncated.entries.len(), 512);
    assert!(!not_truncated.truncated);
}

#[test]
fn utf16_offsets_count_astral_scalars() {
    let view = "😀é\\section{A}\n𝄞\\input{b}";
    let result = outline(view);
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].start_utf16, 3);
    assert_eq!(result.entries[1].start_utf16, 17);
}

fn char_at_utf16(view: &str, offset: u32) -> Option<char> {
    let mut seen = 0u32;
    for ch in view.chars() {
        if seen == offset {
            return Some(ch);
        }
        seen += ch.len_utf16() as u32;
    }
    None
}

#[test]
fn properties_random_inputs_never_panic_and_offsets_are_exact() {
    let pieces = [
        "\\section{",
        "\\subsection",
        "}",
        "{",
        "}",
        "[",
        "]",
        "\\",
        "\\%",
        "%",
        " ",
        "\n",
        "\t",
        "a",
        "文",
        "😀",
        "\\input",
        "\\include",
        "*",
        "\\part[x]{y}",
    ];
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..120 {
        let len = (next() % 140) as usize;
        let mut view = String::new();
        for _ in 0..len {
            view.push_str(pieces[(next() as usize) % pieces.len()]);
        }
        let before = view.clone();
        let first = outline(&view);
        let second = outline(&view);
        assert_eq!(first, second);
        assert_eq!(view, before);
        assert!(first.entries.len() <= 512);
        for entry in &first.entries {
            assert!(entry.label.chars().count() <= 200);
            assert_eq!(char_at_utf16(&view, entry.start_utf16), Some('\\'));
        }
    }
}

#[test]
fn four_million_scalar_unstructured_view_scans_with_bounded_output() {
    let view = "abc ".repeat(1_000_000);
    assert_eq!(view.chars().count(), 4_000_000);
    let result = outline(&view);
    assert!(result.entries.is_empty());
    assert!(!result.truncated);
}
