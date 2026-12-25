use nekooffice_tex::{EditOutcome, TexOpenError, TexSource};

#[test]
fn blank_is_empty_and_accepts_unicode_unknown_commands() {
    let mut source = TexSource::new_blank();
    assert_eq!(source.view(), "");
    assert_eq!(source.bytes(), b"");
    assert_eq!(
        source.apply_view_change("\\unknown{文}\n").unwrap(),
        EditOutcome::Changed
    );
    assert_eq!(source.view(), "\\unknown{文}\n");
    assert_eq!(source.bytes(), "\\unknown{文}\n".as_bytes());
}

#[test]
fn bom_and_every_original_line_ending_survive_untouched_regions() {
    let bytes = b"\xEF\xBB\xBFa\r\nb\rc\nd";
    let mut source = TexSource::from_bytes(bytes).unwrap();
    assert_eq!(source.view(), "a\nb\nc\nd");
    assert_eq!(source.bytes(), bytes);
    source.apply_view_change("a\nB\nc\nd").unwrap();
    assert_eq!(source.bytes(), b"\xEF\xBB\xBFa\r\nB\rc\nd");
}

#[test]
fn deleted_newline_removes_the_complete_terminator() {
    let mut source = TexSource::from_bytes(b"a\r\nb").unwrap();
    source.apply_view_change("ab").unwrap();
    assert_eq!(source.bytes(), b"ab");
}

#[test]
fn inserted_newline_uses_nearest_original_before_then_after_then_lf() {
    let mut source = TexSource::from_bytes(b"a\r\nb\nc").unwrap();
    source.apply_view_change("a\r\nX\nY\nb\nc").unwrap();
    assert_eq!(source.bytes(), b"a\r\nX\r\nY\r\nb\nc");

    let mut first = TexSource::from_bytes(b"a\r\nb").unwrap();
    first.apply_view_change("X\na\r\nb").unwrap();
    assert_eq!(first.bytes(), b"X\r\na\r\nb");

    let mut empty = TexSource::new_blank();
    empty.apply_view_change("a\nb").unwrap();
    assert_eq!(empty.bytes(), b"a\nb");
    // A newly inserted terminator is not an original terminator.
    empty.apply_view_change("a\nb\nc\nd").unwrap();
    assert_eq!(empty.bytes(), b"a\nb\nc\nd");
}

#[test]
fn bom_only_stays_bom_only_after_clearing_and_inserted_bom_char_is_content() {
    let mut source = TexSource::from_bytes(b"\xEF\xBB\xBF").unwrap();
    assert_eq!(source.view(), "");
    source.apply_view_change("x").unwrap();
    assert_eq!(source.bytes(), b"\xEF\xBB\xBFx");
    source.apply_view_change("").unwrap();
    assert_eq!(source.bytes(), b"\xEF\xBB\xBF");

    let mut no_bom = TexSource::new_blank();
    no_bom.apply_view_change("\u{feff}").unwrap();
    assert_eq!(no_bom.view(), "\u{feff}");
    assert_eq!(no_bom.bytes(), "\u{feff}".as_bytes());
}

#[test]
fn callback_crlf_and_cr_are_newline_requests_without_changing_view() {
    let mut source = TexSource::from_bytes(b"a\r\nb").unwrap();
    assert_eq!(
        source.apply_view_change("a\r\nb").unwrap(),
        EditOutcome::Unchanged
    );
    source.apply_view_change("a\r\nc").unwrap();
    assert_eq!(source.bytes(), b"a\r\nc");
}

#[test]
fn scalar_boundaries_never_split_combining_characters() {
    let mut source = TexSource::new_blank();
    source.apply_view_change("e\u{301}\n文").unwrap();
    source.apply_view_change("e\u{301}\n字").unwrap();
    assert_eq!(source.bytes(), "e\u{301}\n字".as_bytes());
    assert_eq!(source.view().chars().count(), 4);
}

#[test]
fn invalid_nul_and_boundary_inputs_are_refused_without_truncation() {
    assert!(matches!(
        TexSource::from_bytes(b"ok\xFF"),
        Err(TexOpenError::InvalidUtf8 { valid_up_to: 2 })
    ));
    assert!(matches!(
        TexSource::from_bytes(b"a\0b"),
        Err(TexOpenError::NulUnsupported)
    ));
    let at_limit = "文".repeat(nekooffice_tex::MAX_SOURCE_BYTES / 3);
    assert!(TexSource::from_bytes(at_limit.as_bytes()).is_ok());
    let over = vec![b'x'; nekooffice_tex::MAX_SOURCE_BYTES + 1];
    assert!(matches!(
        TexSource::from_bytes(&over),
        Err(TexOpenError::SourceTooLarge)
    ));
    let too_many_scalars = vec![b'x'; nekooffice_tex::MAX_VIEW_SCALARS + 1];
    assert!(matches!(
        TexSource::from_bytes(&too_many_scalars),
        Err(TexOpenError::ViewTooLarge)
    ));
    let mut at_limit_source = TexSource::from_bytes(at_limit.as_bytes()).unwrap();
    let before = at_limit_source.bytes().len();
    assert_eq!(
        at_limit_source.apply_view_change(&format!("{at_limit}abc")),
        Err(nekooffice_tex::EditRefusal::SourceTooLarge)
    );
    assert_eq!(at_limit_source.bytes().len(), before);
    let mut source = TexSource::new_blank();
    source.apply_view_change("seed").unwrap();
    assert!(source.apply_view_change("bad\0").is_err());
    assert_eq!(source.bytes(), b"seed");
}
