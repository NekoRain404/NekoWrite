//! Behavior tests for the in-memory Markdown note source (NKO-101/103).
//!
//! A new note fixes its envelope from the empty string once, so frontmatter
//! shaped input stays literal body text. An imported source keeps its captured
//! envelope and every later edit goes through `replace_body` semantics.

use nekooffice_note::{Envelope, NoteSource};

#[test]
fn blank_note_has_empty_body_assembled_and_no_frontmatter() {
    let note = NoteSource::blank();
    assert_eq!(note.body(), "");
    assert_eq!(note.assembled(), "");
    assert_eq!(note.original(), "");
    assert!(note.is_pristine());
}

#[test]
fn frontmatter_shaped_input_stays_literal_body_on_a_new_note() {
    let input = "---\ntitle: x\n---\nbody\n";
    let mut note = NoteSource::blank();
    note.set_body(input);

    assert_eq!(note.body(), input);
    assert_eq!(note.assembled(), input);
    assert_eq!(note.original(), "");
    assert_eq!(note.assembled_with(input), input);
    assert!(!note.is_pristine());

    let delimiter_only = "---\n---\n";
    note.set_body(delimiter_only);
    assert_eq!(note.body(), delimiter_only);
    assert_eq!(note.assembled(), delimiter_only);
}

#[test]
fn clearing_body_leaves_empty_assembled_and_returns_pristine() {
    let mut note = NoteSource::blank();
    note.set_body("one\ntwo\n");
    assert_eq!(note.assembled(), "one\ntwo\n");
    assert!(!note.is_pristine());

    note.set_body("");
    assert_eq!(note.body(), "");
    assert_eq!(note.assembled(), "");
    assert_eq!(note.original(), "");
    assert!(note.is_pristine());
}

#[test]
fn from_source_preserves_envelope_and_assembled_equals_input() {
    let sources = [
        "",
        "one line, no break",
        "\u{feff}# Title\n\nbody\n",
        "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n",
        "---\ntitle: x\n---",
        "---\ntitle: x\n---\n",
        "---\n---\n\n# Body\n",
        "   \n",
        "---\r\ntitle: x\n---\r\nb1\nb2\r\n",
    ];
    for source in sources {
        let note = NoteSource::from_source(source);
        let envelope = Envelope::read(source);
        assert_eq!(note.original(), source, "source {source:?}");
        assert_eq!(note.body(), envelope.body(), "source {source:?}");
        assert_eq!(note.assembled(), source, "source {source:?}");
        assert_eq!(
            note.assembled_with(note.body()),
            source,
            "source {source:?}"
        );
        assert!(note.is_pristine(), "source {source:?}");
    }
}

#[test]
fn from_source_set_body_keeps_the_raw_prefix_and_bom() {
    let source = "\u{feff}---\r\ntitle: 你好\r\n---\r\n\r\n旧 body\r\n";
    let mut note = NoteSource::from_source(source);
    assert_eq!(note.body(), "旧 body\r\n");

    let replacement = "新 body\n<Callout {...props} />\n";
    note.set_body(replacement);
    assert_eq!(note.body(), replacement);
    assert_eq!(
        note.assembled(),
        "\u{feff}---\r\ntitle: 你好\r\n---\r\n\r\n新 body\n<Callout {...props} />\n"
    );
    assert_eq!(note.original(), source);
    assert!(!note.is_pristine());

    note.set_body("旧 body\r\n");
    assert_eq!(note.assembled(), source);
    assert!(note.is_pristine());
}

#[test]
fn from_source_without_frontmatter_keeps_the_bom_and_replaces_verbatim() {
    let mut note = NoteSource::from_source("\u{feff}old\r\n");
    assert_eq!(note.body(), "old\r\n");
    note.set_body("new\r\n");
    assert_eq!(note.body(), "new\r\n");
    assert_eq!(note.assembled(), "\u{feff}new\r\n");
    assert_eq!(note.original(), "\u{feff}old\r\n");
}

#[test]
fn from_source_unterminated_frontmatter_adds_one_separator_only() {
    let mut note = NoteSource::from_source("---\ntitle: x\n---");
    assert_eq!(note.body(), "");
    note.set_body("body\n");
    assert_eq!(note.assembled(), "---\ntitle: x\n---\nbody\n");
    note.set_body("body2");
    assert_eq!(note.assembled(), "---\ntitle: x\n---\nbody2");
}

#[test]
fn repeated_replacements_preserve_cjk_and_jsx_bytes() {
    let mut note = NoteSource::blank();
    let first = "---\n<Callout {...props}>\n{a * b}\n你好，世界！\n</Callout>\n";
    note.set_body(first);
    assert_eq!(note.body(), first);
    assert_eq!(note.assembled(), first);

    let second = "<Unknown foo=\"unterminated>\\<x {...p} />\n";
    note.set_body(second);
    assert_eq!(note.body(), second);
    assert_eq!(note.assembled(), second);

    note.set_body(first);
    assert_eq!(note.assembled(), first);
}

#[test]
fn rejected_candidate_preview_does_not_change_the_source() {
    let mut blank = NoteSource::blank();
    blank.set_body("accepted\n");
    let rejected = "rejected\n";
    assert_eq!(blank.assembled_with(rejected), rejected);
    assert_eq!(blank.body(), "accepted\n");
    assert_eq!(blank.assembled(), "accepted\n");
    assert_eq!(blank.original(), "");
    assert!(!blank.is_pristine());

    let original = "---\ntitle: x\n---\n\naccepted\n";
    let imported = NoteSource::from_source(original);
    assert_eq!(
        imported.assembled_with(rejected),
        "---\ntitle: x\n---\n\nrejected\n"
    );
    assert_eq!(imported.body(), "accepted\n");
    assert_eq!(imported.assembled(), original);
    assert_eq!(imported.original(), original);
    assert!(imported.is_pristine());
}

#[test]
fn same_body_replacement_keeps_the_source_and_pristine_state() {
    let mut note = NoteSource::blank();
    note.set_body("same\n");
    let before = note.assembled();
    note.set_body("same\n");
    assert_eq!(note.body(), "same\n");
    assert_eq!(note.assembled(), before);
    assert_eq!(note.original(), "");

    let original = "---\ntitle: x\n---\n\nbody\n";
    let mut imported = NoteSource::from_source(original);
    imported.set_body("body\n");
    assert_eq!(imported.body(), "body\n");
    assert_eq!(imported.assembled(), original);
    assert!(imported.is_pristine());
}
