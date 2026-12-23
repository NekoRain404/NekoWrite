//! Behavior tests for the Markdown source envelope (NKO-012 rules migrated for
//! the NKO-101/103 in-memory note source).
//!
//! Only the source-edit path (`read`/`body`/`original`/`replace_body`) is
//! covered. The model serializer `write` path is intentionally not migrated
//! because this slice has no model consumer.

use nekooffice_note::Envelope;

fn read(source: &str) -> Envelope {
    Envelope::read(source)
}

#[test]
fn separator_ending_defaults_to_lf_and_crlf_is_counted_once() {
    assert_eq!(read("---\n---").replace_body("a\n"), "---\n---\na\n");
    assert_eq!(read("---\r\n---").replace_body("a\n"), "---\r\n---\r\na\n");
    assert_eq!(
        read("---\r\ntitle: x\r\n---").replace_body("a"),
        "---\r\ntitle: x\r\n---\r\na"
    );
}

#[test]
fn separator_ending_follows_majority_and_ties_go_to_lf() {
    // One LF vote.
    assert_eq!(
        read("---\ntitle: x\n---").replace_body("a"),
        "---\ntitle: x\n---\na"
    );
    // One CRLF vote versus one LF vote: tie goes to LF.
    assert_eq!(
        read("---\r\ntitle: x\n---").replace_body("a"),
        "---\r\ntitle: x\n---\na"
    );
    // Two CRLF votes versus one LF vote.
    assert_eq!(
        read("---\r\ntitle: x\r\nfoo: y\n---").replace_body("a"),
        "---\r\ntitle: x\r\nfoo: y\n---\r\na"
    );
    // One CRLF vote versus two LF votes.
    assert_eq!(
        read("---\r\ntitle: x\nfoo: y\n---").replace_body("a"),
        "---\r\ntitle: x\nfoo: y\n---\na"
    );
}

#[test]
fn bom_is_stripped_from_body_and_original_keeps_it_byte_for_byte() {
    let source = "\u{feff}# Title\n\nbody\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "# Title\n\nbody\n");
    assert_eq!(envelope.replace_body(envelope.body()), source);
}

#[test]
fn bom_only_file_stays_a_bom_only_file() {
    let source = "\u{feff}";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "");
    assert_eq!(envelope.replace_body(""), source);
    assert_eq!(envelope.replace_body("body"), "\u{feff}body");
}

#[test]
fn bom_not_at_the_start_is_content_not_a_bom() {
    let source = "# a\u{feff}b\n";
    let envelope = read(source);
    assert!(envelope.body().contains('\u{feff}'));
    assert_eq!(envelope.body(), source);
    assert_eq!(envelope.replace_body(envelope.body()), source);
}

#[test]
fn frontmatter_is_found_behind_a_bom() {
    let source = "\u{feff}---\ntitle: x\n---\n\nbody\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "body\n");
    assert_eq!(envelope.replace_body("body\n"), source);
    assert_eq!(
        envelope.replace_body("new\n"),
        "\u{feff}---\ntitle: x\n---\n\nnew\n"
    );
}

#[test]
fn bom_crlf_and_frontmatter_round_trip() {
    let source = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "body\r\n");
    assert_eq!(envelope.replace_body(envelope.body()), source);
}

#[test]
fn frontmatter_is_recognised_only_as_a_complete_leading_block() {
    let valid = "---\ntitle: x\n---\n\nbody\n";
    assert_eq!(read(valid).body(), "body\n");
    assert_eq!(read(valid).replace_body("body\n"), valid);

    let empty = "---\n---\n\n# Body\n";
    assert_eq!(read(empty).body(), "# Body\n");
    assert_eq!(read(empty).replace_body("# Body\n"), empty);

    let cases = [
        "--- \ntitle: x\n---\n\nbody\n",
        "----\ntitle: x\n---\n\nbody\n",
        "---\ntitle: x\n---x\n\nbody\n",
        "---\ntitle: x\n\nbody\n",
        "text\n---\ntitle: x\n---\n\nbody\n",
        "---\n---\r",
        "---",
    ];
    for source in cases {
        let envelope = read(source);
        assert_eq!(envelope.body(), source, "must not split {source:?}");
        assert_eq!(
            envelope.replace_body(envelope.body()),
            source,
            "source {source:?}"
        );
    }
}

#[test]
fn closing_delimiter_must_stop_the_line_and_a_later_one_is_found() {
    let source = "---\n---x\n---\nbody\n";
    assert_eq!(read(source).body(), "body\n");

    let embedded = "---\ntitle: ---\n---\n\nbody\n";
    assert_eq!(read(embedded).body(), "body\n");

    let trailing = "---\ntitle: x\n---\nnext\n";
    assert_eq!(read(trailing).body(), "next\n");
}

#[test]
fn frontmatter_only_shapes_are_preserved_by_replace_body() {
    for source in [
        "---\ntitle: x\n---",
        "---\ntitle: x\n---\n",
        "---\ntitle: x\n---\n\n",
        "---\r\ntitle: x\r\n---",
        "---\n---",
        "",
        "\u{feff}",
    ] {
        let envelope = read(source);
        assert_eq!(envelope.original(), source, "source {source:?}");
        assert_eq!(
            envelope.replace_body(envelope.body()),
            source,
            "source {source:?}"
        );
    }
}

#[test]
fn source_replace_preserves_the_raw_prefix_and_raw_body() {
    let source = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\n旧 body\r\n";
    let envelope = read(source);
    let edited = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\n新 body\n<Callout {...props} />\n";
    assert_eq!(
        envelope.replace_body("新 body\n<Callout {...props} />\n"),
        edited
    );
    assert_eq!(envelope.original(), source);
}

#[test]
fn source_replace_does_not_normalise_a_minority_frontmatter() {
    let source = "---\r\ntitle: x\r\n---\r\n\r\nb1\nb2\nb3\nb4\nb5\n";
    let envelope = read(source);
    assert_eq!(
        envelope.replace_body("new\n"),
        "---\r\ntitle: x\r\n---\r\n\r\nnew\n"
    );
    assert_eq!(envelope.body(), "b1\nb2\nb3\nb4\nb5\n");
    assert_eq!(envelope.original(), source);
}

#[test]
fn source_replace_adds_one_document_ending_after_unterminated_frontmatter() {
    let lf = read("---\ntitle: x\n---");
    assert_eq!(lf.body(), "");
    assert_eq!(lf.replace_body("body\n"), "---\ntitle: x\n---\nbody\n");

    let crlf = read("---\r\ntitle: x\r\n---");
    assert_eq!(crlf.replace_body("body"), "---\r\ntitle: x\r\n---\r\nbody");

    let bom = read("\u{feff}---\ntitle: x\n---");
    assert_eq!(bom.replace_body("body"), "\u{feff}---\ntitle: x\n---\nbody");

    assert_eq!(lf.replace_body(""), "---\ntitle: x\n---");

    let once = lf.replace_body("body");
    let twice = read(&once).replace_body("body2");
    assert_eq!(twice, "---\ntitle: x\n---\nbody2");
}

#[test]
fn source_replace_does_not_restore_explicitly_cleared_whitespace() {
    let envelope = read("---\ntitle: x\n---\n \n");
    assert_eq!(envelope.replace_body(""), "---\ntitle: x\n---\n");

    let blank = read("   \n");
    assert_eq!(blank.body(), "   \n");
    assert_eq!(blank.replace_body(""), "");
    assert_eq!(read("\u{feff}   \n").replace_body(""), "\u{feff}");
}

#[test]
fn source_replace_without_frontmatter_keeps_the_bom_and_body_verbatim() {
    assert_eq!(read("old\n").replace_body("new"), "new");
    assert_eq!(read(" \n").replace_body(""), "");
    assert_eq!(
        read("\u{feff}old\r\n").replace_body("new\r\n"),
        "\u{feff}new\r\n"
    );
}

#[test]
fn cjk_and_jsx_bytes_survive_replace_without_reinterpretation() {
    let source = "---\r\ntitle: 你好\r\n---\r\n\r\n<Callout {...props}>\r\n{a * b}\r\n你好，世界！\r\n</Callout>\r\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(
        envelope.body(),
        "<Callout {...props}>\r\n{a * b}\r\n你好，世界！\r\n</Callout>\r\n"
    );
    assert_eq!(envelope.replace_body(envelope.body()), source);

    let malformed = "<Callout foo=\"unterminated>\\<x {...p} />\n";
    let envelope = read(malformed);
    assert_eq!(envelope.body(), malformed);
    assert_eq!(envelope.replace_body(envelope.body()), malformed);
}

#[test]
fn unknown_mdx_is_preserved_as_opaque_source_and_never_executed() {
    let source = "---\ntitle: 未知\n---\n\nimport Thing from './Thing.mdx'\n\nexport const value = {1 + 2}\n\n<UnknownComponent data={value} />\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(
        envelope.body(),
        "import Thing from './Thing.mdx'\n\nexport const value = {1 + 2}\n\n<UnknownComponent data={value} />\n"
    );
    assert_eq!(envelope.replace_body(envelope.body()), source);

    let replacement = "<Unknown {...props}>\n{not a parser error}\n</Unknown>\n";
    assert_eq!(
        envelope.replace_body(replacement),
        format!("---\ntitle: 未知\n---\n\n{replacement}")
    );
}

#[test]
fn original_is_always_the_exact_input_even_for_mixed_endings() {
    let source = "---\r\ntitle: x\n---\r\nb1\nb2\r\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "b1\nb2\r\n");
    assert_eq!(
        envelope.replace_body("new\n"),
        "---\r\ntitle: x\n---\r\nnew\n"
    );
}

#[test]
fn empty_header_closes_at_the_first_of_three_delimiter_lines() {
    let source = "---\n---\n---\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "---\n");
    assert_eq!(envelope.replace_body(envelope.body()), source);
    assert_eq!(envelope.replace_body(""), "---\n---\n");
}

#[test]
fn empty_header_keeps_the_example_body_and_later_horizontal_rule() {
    let source = "---\n---\n正文\n---\n尾";
    let envelope = read(source);
    assert_eq!(envelope.body(), "正文\n---\n尾");
    assert_eq!(envelope.replace_body(envelope.body()), source);
    assert_eq!(envelope.replace_body(""), "---\n---\n");
}

#[test]
fn empty_header_does_not_swallow_a_blank_line_or_body_horizontal_rule() {
    let source = "---\n---\n\n正文\n\n---\n\n尾\n";
    let envelope = read(source);
    assert_eq!(envelope.body(), "正文\n\n---\n\n尾\n");
    assert_eq!(envelope.replace_body(envelope.body()), source);
    assert_eq!(envelope.replace_body(""), "---\n---\n\n");
}

#[test]
fn empty_header_boundary_preserves_bom_and_crlf_for_read_replace_clear() {
    let source = "\u{feff}---\r\n---\r\n\r\n正文\r\n\r\n---\r\n\r\n尾\r\n";
    let envelope = read(source);
    assert_eq!(envelope.original(), source);
    assert_eq!(envelope.body(), "正文\r\n\r\n---\r\n\r\n尾\r\n");
    assert_eq!(envelope.replace_body(envelope.body()), source);
    let cleared = "\u{feff}---\r\n---\r\n\r\n";
    assert_eq!(envelope.replace_body(""), cleared);
}
