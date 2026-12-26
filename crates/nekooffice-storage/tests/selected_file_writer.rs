use nekooffice_storage::selected_file::{SelectedFileTarget, SelectedFileTargetError};

#[test]
fn docx_and_odt_targets_accept_case_insensitive_leaf_only() {
    for raw in ["/tmp/a.docx", "/tmp/B.DOCX", "/tmp/c.odt", "/tmp/D.Odt"] {
        let target = if raw.to_ascii_lowercase().ends_with(".docx") {
            SelectedFileTarget::new_docx(raw)
        } else {
            SelectedFileTarget::new_odt(raw)
        };
        assert!(target.is_ok(), "{raw}");
    }
    for raw in [
        "/tmp/a.tex",
        "/tmp/a.md",
        "/tmp/a.docx.txt",
        "/tmp/a",
        "/tmp/a.",
    ] {
        assert_eq!(
            SelectedFileTarget::new_docx(raw).expect_err("reject"),
            SelectedFileTargetError::UnsupportedExtension
        );
        assert_eq!(
            SelectedFileTarget::new_odt(raw).expect_err("reject"),
            SelectedFileTargetError::UnsupportedExtension
        );
    }
}

#[test]
fn docx_and_odt_targets_reuse_structural_errors() {
    for (raw, expected) in [
        ("relative.docx", SelectedFileTargetError::Relative),
        ("/tmp/../a.docx", SelectedFileTargetError::ParentDirectory),
        ("/tmp//a.docx", SelectedFileTargetError::EmptySegment),
        ("/tmp/a.docx\0", SelectedFileTargetError::NulByte),
    ] {
        assert_eq!(
            SelectedFileTarget::new_docx(raw).expect_err(raw),
            expected,
            "{raw}"
        );
    }
    assert_eq!(
        SelectedFileTarget::new_odt("/tmp/a.docx").expect_err("odt only"),
        SelectedFileTargetError::UnsupportedExtension
    );
    assert_eq!(
        SelectedFileTarget::new_docx("/tmp/a.odt").expect_err("docx only"),
        SelectedFileTargetError::UnsupportedExtension
    );
}

#[test]
fn existing_md_mdx_tex_policies_are_unchanged() {
    assert!(SelectedFileTarget::new("/tmp/a.md").is_ok());
    assert!(SelectedFileTarget::new_tex("/tmp/a.tex").is_ok());
    assert_eq!(
        SelectedFileTarget::new("/tmp/a.docx").expect_err("md policy"),
        SelectedFileTargetError::UnsupportedExtension
    );
    assert_eq!(
        SelectedFileTarget::new_tex("/tmp/a.odt").expect_err("tex policy"),
        SelectedFileTargetError::UnsupportedExtension
    );
}

#[test]
fn docx_and_odt_targets_keep_special_leaf_bytes_without_normalizing() {
    let raw = "/tmp/weird\u{202E}\u{0001}\\name.DOCX";
    let target = SelectedFileTarget::new_docx(raw).expect("docx special leaf");
    assert_eq!(target.leaf_str(), "weird\u{202E}\u{0001}\\name.DOCX");
    assert_eq!(target.as_os_str(), std::ffi::OsStr::new(raw));
    let debug = format!("{target:?}");
    assert!(!debug.contains("weird"));
    assert!(!debug.contains("name.DOCX"));
    assert!(debug.contains("leaf_len="));
    let odt = SelectedFileTarget::new_odt("/tmp/\u{202E}report.OdT").expect("odt bidi");
    assert_eq!(odt.leaf_str(), "\u{202E}report.OdT");
    assert_eq!(
        SelectedFileTarget::new_odt("/tmp/a\\b.docx").expect_err("wrong extension"),
        SelectedFileTargetError::UnsupportedExtension
    );
}
