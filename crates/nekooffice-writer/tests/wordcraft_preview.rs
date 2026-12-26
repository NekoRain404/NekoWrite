use std::sync::Arc;

use nekooffice_writer::{
    DocFileFormat, WordcraftCodec, WriterCodecError, WriterCodecPort, WriterPreview, truncate_chars,
};
use wordcraft_doc::props::{TableLook, TableProps};
use wordcraft_doc::styles::{Style, StyleKind, TableStyleParts};
use wordcraft_doc::{
    Block, CharProps, Document, Paragraph, Revision, RevisionKind, Row, Table, para_block,
};

fn paragraph(text: &str, props: CharProps) -> Arc<Block> {
    para_block(Paragraph::with_text(text, props))
}

fn hidden(props: CharProps) -> CharProps {
    CharProps {
        hidden: Some(true),
        ..props
    }
}

fn deleted(props: CharProps) -> CharProps {
    CharProps {
        del: Some(0),
        ..props
    }
}

fn protected_paragraphs() -> Document {
    let mut document = Document::new();
    document.revisions.push(Revision::new(
        RevisionKind::Delete,
        "Reviewer",
        "2026-12-26T00:00:00Z",
    ));

    let mut direct = Paragraph::with_text("Visible ", CharProps::default());
    direct
        .insert_text(direct.len(), "HIDDEN_DIRECT", &hidden(CharProps::default()))
        .expect("insert direct hidden");
    direct
        .insert_text(
            direct.len(),
            " web",
            &CharProps {
                web_hidden: Some(true),
                ..CharProps::default()
            },
        )
        .expect("insert web hidden");

    let mut styled = Paragraph::with_text("Styled ", CharProps::default());
    styled
        .insert_text(
            styled.len(),
            "HIDDEN_STYLE",
            &CharProps {
                style: Some("HiddenChar".into()),
                ..CharProps::default()
            },
        )
        .expect("insert style hidden");

    let mut revision = Paragraph::with_text("Visible ", CharProps::default());
    revision
        .insert_text(
            revision.len(),
            "DELETED_TRACK",
            &deleted(CharProps::default()),
        )
        .expect("insert deleted");

    let hidden_style = Style {
        id: "HiddenChar".into(),
        name: "HiddenChar".into(),
        kind: StyleKind::Character,
        chr: hidden(CharProps::default()),
        ..Style::default()
    };
    Arc::make_mut(&mut document.styles).upsert(hidden_style);

    document.body = vec![
        Arc::new(Block::Para(direct)),
        Arc::new(Block::Para(styled)),
        Arc::new(Block::Para(revision)),
        paragraph("Visible tail", CharProps::default()),
    ];
    document
}

fn table_style_hidden_document() -> Document {
    let mut document = Document::new();
    let style = Style {
        id: "HiddenHeader".into(),
        name: "HiddenHeader".into(),
        kind: StyleKind::Table,
        table: Some(TableStyleParts {
            header_chr: hidden(CharProps::default()),
            ..TableStyleParts::default()
        }),
        ..Style::default()
    };
    Arc::make_mut(&mut document.styles).upsert(style);

    let table = Table {
        props: TableProps {
            style: Some("HiddenHeader".into()),
            look: TableLook {
                header_row: true,
                ..TableLook::default()
            },
            ..TableProps::default()
        },
        grid: vec![100.0],
        rows: vec![
            Row {
                props: Default::default(),
                cells: vec![wordcraft_doc::Cell::with_text("HIDDEN_TABLE_HEADER")],
                controls: Default::default(),
            },
            Row {
                props: Default::default(),
                cells: vec![wordcraft_doc::Cell::with_text("Visible cell")],
                controls: Default::default(),
            },
        ],
        controls: Default::default(),
    };
    document.body = vec![Arc::new(Block::Table(table))];
    document
}

#[test]
fn truncates_at_scalar_boundary_without_splitting_utf8() {
    let preview = truncate_chars("aé😀z".to_owned(), 3);
    assert_eq!(preview.text, "aé😀");
    assert!(preview.truncated);
    let exact = truncate_chars("aé😀".to_owned(), 3);
    assert_eq!(exact.text, "aé😀");
    assert!(!exact.truncated);
}

#[test]
fn debug_hides_preview_text() {
    let preview = WriterPreview {
        text: "SECRET_CANARY".to_owned(),
        truncated: false,
    };
    let debug = format!("{preview:?}");
    assert!(!debug.contains("SECRET_CANARY"));
    assert!(debug.contains("text_len"));
}

#[test]
fn docx_preview_omits_hidden_style_and_tracked_deletion_and_keeps_visible() {
    let document = protected_paragraphs();
    let bytes = wordcraft_docx::write(&document).expect("write docx fixture");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Docx, &bytes, 1000)
        .expect("docx preview");
    assert!(preview.text.contains("Visible"));
    assert!(preview.text.contains("Styled"));
    assert!(preview.text.contains(" web"));
    assert!(preview.text.contains("Visible tail"));
    for canary in ["HIDDEN_DIRECT", "HIDDEN_STYLE", "DELETED_TRACK"] {
        assert!(
            !preview.text.contains(canary),
            "preview leaked {canary}: {:?}",
            preview.text
        );
    }
}

#[test]
fn odt_preview_omits_hidden_and_tracked_deletion_and_keeps_visible() {
    let document = protected_paragraphs();
    let bytes = wordcraft_formats::odt::export(&document).expect("write odt fixture");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Odt, &bytes, 1000)
        .expect("odt preview");
    assert!(preview.text.contains("Visible"));
    assert!(preview.text.contains("Styled"));
    assert!(preview.text.contains("Visible tail"));
    for canary in ["HIDDEN_DIRECT", "HIDDEN_STYLE", "DELETED_TRACK"] {
        assert!(
            !preview.text.contains(canary),
            "preview leaked {canary}: {:?}",
            preview.text
        );
    }
}

#[test]
fn docx_preview_omits_table_style_hidden_header_and_keeps_body() {
    let document = table_style_hidden_document();
    let bytes = wordcraft_docx::write(&document).expect("write table docx fixture");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Docx, &bytes, 1000)
        .expect("docx table preview");
    assert!(preview.text.contains("Visible cell"));
    assert!(
        !preview.text.contains("HIDDEN_TABLE_HEADER"),
        "{:?}",
        preview.text
    );
}

#[test]
fn password_protected_docx_is_rejected_without_decrypting() {
    let document = Document::from_text("Visible");
    let bytes = wordcraft_docx::write(&document).expect("write docx fixture");
    let encrypted = wordcraft_docx::encrypt(&bytes, "secret").expect("encrypt fixture");
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Docx, &encrypted, 100),
        Err(WriterCodecError::PasswordProtected)
    );
}

#[test]
fn malformed_and_wrong_container_are_finite_errors() {
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Docx, b"not a zip", 100),
        Err(WriterCodecError::InvalidDocument)
    );
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, b"not a zip", 100),
        Err(WriterCodecError::InvalidDocument)
    );
    let valid_docx = wordcraft_docx::write(&Document::from_text("x")).expect("write");
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &valid_docx, 100),
        Err(WriterCodecError::InvalidDocument)
    );
}

#[test]
fn input_boundary_accepts_exact_limit_and_rejects_one_over() {
    let exact = vec![0u8; nekooffice_writer::MAX_WRITER_FILE_BYTES];
    for format in [DocFileFormat::Docx, DocFileFormat::Odt] {
        assert_eq!(
            WordcraftCodec.preview(format, &exact, 100),
            Err(WriterCodecError::InvalidDocument)
        );
    }
    let over = vec![0u8; nekooffice_writer::MAX_WRITER_FILE_BYTES + 1];
    for format in [DocFileFormat::Docx, DocFileFormat::Odt] {
        assert_eq!(
            WordcraftCodec.preview(format, &over, 100),
            Err(WriterCodecError::TooLarge)
        );
    }
}

fn odt_zip(content: &str) -> Vec<u8> {
    let mut writer = craft_zip::Writer::new();
    writer
        .add(
            "mimetype",
            b"application/vnd.oasis.opendocument.text",
            craft_zip::Compression::Stored,
        )
        .expect("mimetype");
    writer
        .add(
            "content.xml",
            content.as_bytes(),
            craft_zip::Compression::Deflated,
        )
        .expect("content");
    writer.finish().expect("zip")
}

#[test]
fn docx_odt_leaf_case_insensitive_and_other_extensions_rejected() {
    assert_eq!(DocFileFormat::Docx.extension(), "docx");
    assert_eq!(DocFileFormat::Odt.extension(), "odt");
    assert_eq!(
        DocFileFormat::from_leaf("Report.DOCX"),
        Some(DocFileFormat::Docx)
    );
    assert_eq!(
        DocFileFormat::from_leaf("report.OdT"),
        Some(DocFileFormat::Odt)
    );
    assert!(DocFileFormat::Docx.matches_leaf("a.DOCX"));
    assert!(DocFileFormat::Odt.matches_leaf("a.odt"));
    for name in [
        "",
        "README",
        ".docx",
        "a.docx.txt",
        "a.doc",
        "a.docm",
        "a.dotx",
        "a.ott",
        "a.tex",
        "a.md",
        "dir/a.docx",
        "dir\\a.odt",
    ] {
        assert_eq!(DocFileFormat::from_leaf(name), None, "{name}");
    }
    assert!(!DocFileFormat::Docx.matches_leaf("a.odt"));
}

#[test]
fn password_protected_odt_is_rejected_without_decrypting() {
    let document = Document::from_text("Visible");
    let bytes = wordcraft_formats::odt::export(&document).expect("write odt fixture");
    let encrypted = wordcraft_formats::odt::encrypt(&bytes, "secret").expect("encrypt odt");
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &encrypted, 100),
        Err(WriterCodecError::PasswordProtected)
    );
}

#[test]
fn odt_hidden_section_is_omitted_and_visible_kept() {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text><text:p>Shown.</text:p><text:section text:name="Hidden" text:display="none"><text:p>HIDDEN_SECTION</text:p><text:list><text:list-item><text:p>HIDDEN_ITEM</text:p></text:list-item></text:list></text:section><text:p>Shown again.</text:p></office:text></office:body></office:document-content>"#;
    let preview = WordcraftCodec
        .preview(DocFileFormat::Odt, &odt_zip(content), 1000)
        .expect("odt hidden section");
    assert!(preview.text.contains("Shown."));
    assert!(preview.text.contains("Shown again."));
    assert!(!preview.text.contains("HIDDEN_SECTION"));
    assert!(!preview.text.contains("HIDDEN_ITEM"));
}

#[test]
fn hidden_only_and_truncation_boundary_ignore_hidden_text() {
    let mut hidden_only = Document::new();
    hidden_only.body = vec![paragraph("HIDDEN_ONLY", hidden(CharProps::default()))];
    let bytes = wordcraft_docx::write(&hidden_only).expect("write hidden-only docx");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Docx, &bytes, 100)
        .expect("hidden-only preview");
    assert_eq!(preview.text, "");
    assert!(!preview.truncated);

    let mut exact = Document::new();
    let mut p = Paragraph::with_text("12345", CharProps::default());
    p.insert_text(p.len(), "HIDDEN", &hidden(CharProps::default()))
        .expect("insert hidden");
    exact.body = vec![Arc::new(Block::Para(p))];
    let bytes = wordcraft_docx::write(&exact).expect("write exact docx");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Docx, &bytes, 5)
        .expect("exact preview");
    assert_eq!(preview.text, "12345");
    assert!(!preview.truncated);
    let mut over = Document::new();
    let mut p = Paragraph::with_text("123456", CharProps::default());
    p.insert_text(p.len(), "HIDDEN", &hidden(CharProps::default()))
        .expect("insert hidden");
    over.body = vec![Arc::new(Block::Para(p))];
    let bytes = wordcraft_docx::write(&over).expect("write over docx");
    let preview = WordcraftCodec
        .preview(DocFileFormat::Docx, &bytes, 5)
        .expect("over preview");
    assert_eq!(preview.text, "12345");
    assert!(preview.truncated);

    let boundary = "a".repeat(nekooffice_writer::MAX_WRITER_PREVIEW_CHARS);
    let exact_preview = truncate_chars(
        boundary.clone(),
        nekooffice_writer::MAX_WRITER_PREVIEW_CHARS,
    );
    assert_eq!(
        exact_preview.text.chars().count(),
        nekooffice_writer::MAX_WRITER_PREVIEW_CHARS
    );
    assert!(!exact_preview.truncated);
    let over_preview = truncate_chars(
        format!("{boundary}a"),
        nekooffice_writer::MAX_WRITER_PREVIEW_CHARS,
    );
    assert_eq!(
        over_preview.text.chars().count(),
        nekooffice_writer::MAX_WRITER_PREVIEW_CHARS
    );
    assert!(over_preview.truncated);
}
