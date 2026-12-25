use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;

use nekooffice_storage::selected_file::{
    MAX_SELECTED_FILE_BYTES, MAX_SELECTED_FILE_NAME_BYTES, SelectedFileTarget,
    SelectedFileTargetError as E,
};

fn os_bytes(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

#[test]
fn selected_file_constants_are_frozen() {
    assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
    assert_eq!(MAX_SELECTED_FILE_NAME_BYTES, 255);
}

#[test]
fn valid_absolutes_derive_parent_and_leaf_with_ascii_case_insensitive_extensions() {
    for (raw, parent, leaf) in [
        ("/nekooffice.md", "/", "nekooffice.md"),
        ("/dir/notes.mdx", "/dir", "notes.mdx"),
        ("/fixture/ROOT/upper.MD", "/fixture/ROOT", "upper.MD"),
        ("/Mixed.MdX", "/", "Mixed.MdX"),
        ("/a/b/file.mD", "/a/b", "file.mD"),
    ] {
        let target = SelectedFileTarget::new(raw).expect("valid selected file target");
        assert_eq!(target.as_os_str(), OsStr::new(raw));
        assert_eq!(target.parent_raw(), OsStr::new(parent));
        assert_eq!(target.leaf_str(), leaf);
        assert_eq!(target.clone(), target);
        let debug = format!("{target:?}");
        assert!(debug.contains("raw_len="));
        assert!(debug.contains("parent_len="));
        assert!(debug.contains("leaf_len="));
        assert!(!debug.contains(raw));
        assert!(!debug.contains(leaf));
    }
}

#[test]
fn non_utf8_parent_bytes_are_preserved_while_leaf_stays_utf8() {
    let raw = os_bytes(b"/private-\xFF\xFE/note.md");
    let target = SelectedFileTarget::new(raw.clone()).expect("raw parent accepted");
    assert_eq!(target.as_os_str(), raw.as_os_str());
    assert_eq!(target.leaf_str(), "note.md");
    // The expected parent is the exact raw byte slice, not a replacement char.
    let expected_parent = os_bytes(b"/private-\xFF\xFE");
    assert_eq!(
        target.parent_raw().as_encoded_bytes(),
        expected_parent.as_encoded_bytes()
    );
    let debug = format!("{target:?}");
    assert!(!debug.contains("private"));
    assert!(!debug.contains("note.md"));
    assert!(!debug.contains('\u{FFFD}'));
}

#[test]
fn leaf_limit_is_measured_in_bytes_and_accepts_255_rejects_256() {
    let leaf_255 = format!("{}.md", "a".repeat(252));
    assert_eq!(leaf_255.len(), 255);
    let target = SelectedFileTarget::new(format!("/dir/{leaf_255}")).expect("255 bytes");
    assert_eq!(target.leaf_str(), leaf_255);

    let leaf_256 = format!("{}.md", "a".repeat(253));
    assert_eq!(leaf_256.len(), 256);
    assert_eq!(
        SelectedFileTarget::new(format!("/dir/{leaf_256}")),
        Err(E::LeafTooLong)
    );

    let multibyte_255 = format!("{}.md", "é".repeat(126));
    assert_eq!(multibyte_255.len(), 255);
    assert!(SelectedFileTarget::new(format!("/dir/{multibyte_255}")).is_ok());
    let multibyte_over = format!("{}.md", "é".repeat(127));
    assert!(multibyte_over.len() > 255);
    assert_eq!(
        SelectedFileTarget::new(format!("/dir/{multibyte_over}")),
        Err(E::LeafTooLong)
    );

    let mdx_255 = format!("{}.mdx", "b".repeat(251));
    assert_eq!(mdx_255.len(), 255);
    assert!(SelectedFileTarget::new(format!("/{mdx_255}")).is_ok());
    let mdx_256 = format!("{}.mdx", "b".repeat(252));
    assert_eq!(mdx_256.len(), 256);
    assert_eq!(
        SelectedFileTarget::new(format!("/{mdx_256}")),
        Err(E::LeafTooLong)
    );
}

#[test]
fn path_shape_rejections_are_exhaustive_and_ordered() {
    let cases: &[(&[u8], E)] = &[
        (b"", E::Empty),
        (b"/a\0.md", E::NulByte),
        (b"\0", E::NulByte),
        (b"note.md", E::Relative),
        (b"./note.md", E::Relative),
        (b"dir/note.md", E::Relative),
        (b"/", E::RootPath),
        (b"/note.md/", E::TrailingSeparator),
        (b"/dir/", E::TrailingSeparator),
        (b"//note.md", E::EmptySegment),
        (b"/dir//note.md", E::EmptySegment),
        (b"/dir///note.md", E::EmptySegment),
        (b"/./note.md", E::CurrentDirectory),
        (b"/dir/./note.md", E::CurrentDirectory),
        (b"/dir/.", E::CurrentDirectory),
        (b"/../note.md", E::ParentDirectory),
        (b"/dir/../note.md", E::ParentDirectory),
        (b"/dir/..", E::ParentDirectory),
    ];
    for (raw, expected) in cases {
        assert_eq!(
            SelectedFileTarget::new(os_bytes(raw)).err(),
            Some(*expected),
            "path {:?}",
            String::from_utf8_lossy(raw)
        );
    }
}

#[test]
fn leaf_encoding_and_final_extension_rejections_are_exhaustive() {
    for raw in [
        b"/dir/\xFF.md".as_slice(),
        b"/dir/note.md\xFF",
        b"/dir/note.\xFE",
    ] {
        assert_eq!(
            SelectedFileTarget::new(os_bytes(raw)).err(),
            Some(E::InvalidLeafEncoding),
            "leaf bytes {:?}",
            raw
        );
    }
    for raw in [
        "/file",
        "/file.txt",
        "/file.md.txt",
        "/file.md.",
        "/file.",
        "/file.m",
        "/file.mdx.",
        "/file.MD.TXT",
        "/dir.v2/file",
        "/file.md ",
    ] {
        assert_eq!(
            SelectedFileTarget::new(raw).err(),
            Some(E::UnsupportedExtension),
            "leaf {raw:?}"
        );
    }
    let error = SelectedFileTarget::new("/private-sentinel.pem").expect_err("unsupported");
    assert_eq!(error, E::UnsupportedExtension);
    let text = format!("{error:?} {error}");
    assert!(!text.contains("private-sentinel"));
}

#[test]
fn new_tex_accepts_only_tex_while_note_constructor_keeps_md_policy() {
    for raw in ["/note.tex", "/dir/Chapters.TEX", "/Mixed.TeX"] {
        let target = SelectedFileTarget::new_tex(raw).expect("valid tex target");
        assert_eq!(target.as_os_str(), OsStr::new(raw));
        assert_eq!(target.leaf_str(), raw.rsplit('/').next().unwrap());
        assert_eq!(SelectedFileTarget::new(raw), Err(E::UnsupportedExtension));
    }
    for raw in ["/note.md", "/note.mdx", "/note.tex.md", "/note.tex."] {
        assert_eq!(
            SelectedFileTarget::new_tex(raw),
            Err(E::UnsupportedExtension),
            "{raw}"
        );
    }
    for (raw, error) in [
        ("relative.tex", E::Relative),
        ("/dir/../x.tex", E::ParentDirectory),
        ("/dir/./x.tex", E::CurrentDirectory),
        ("/dir/x.tex/", E::TrailingSeparator),
        ("/", E::RootPath),
        ("/dir", E::UnsupportedExtension),
    ] {
        assert_eq!(SelectedFileTarget::new_tex(raw), Err(error), "{raw}");
    }
    assert_eq!(
        SelectedFileTarget::new_tex(os_bytes(b"/dir/a\0.tex")),
        Err(E::NulByte)
    );
    assert_eq!(
        SelectedFileTarget::new_tex(os_bytes(b"/dir/\xFF.tex")),
        Err(E::InvalidLeafEncoding)
    );
    let leaf_256 = format!("{}.tex", "a".repeat(252));
    assert_eq!(leaf_256.len(), 256);
    assert_eq!(
        SelectedFileTarget::new_tex(format!("/dir/{leaf_256}")),
        Err(E::LeafTooLong)
    );
}
