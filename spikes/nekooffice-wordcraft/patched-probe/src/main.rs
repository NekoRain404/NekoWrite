//! NKO-008 Wordcraft probe for the fixed consumption revision.
//!
//! Exercises the UI-independent public APIs only:
//! - DOCX save → load → save (including an unmodelled part carried verbatim)
//! - ODT export → import
//! - legacy Word 97-2003 `.doc` (CFB) load, compressed and UTF-16
//! - pagination through `wordcraft-layout` with the pinned test fonts
//! - malformed inputs fail with errors rather than panics
//! - copied LibreOffice reference samples: Wordcraft import/export + part preservation
//! - generated styled DOCX/ODT for the independent system LibreOffice readback check

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use wordcraft_doc::props::{Align, CharProps, ParaProps, Rgb, TextColor};
use wordcraft_doc::{Document, Paragraph, StoryRef, para_block};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zw = craft_zip::Writer::new();
    for (name, bytes) in entries {
        zw.add(name, bytes, craft_zip::Compression::Deflated)
            .expect("zip add");
    }
    zw.finish().expect("zip finish")
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = craft_zip::Archive::open(
        bytes,
        craft_zip::Limits {
            max_entries: 10_000,
            max_total_bytes: 64 << 20,
        },
    )
    .expect("zip open");
    let names: Vec<String> = z.names().map(|n| n.into_owned()).collect();
    let mut out = BTreeMap::new();
    for name in names {
        let b = z
            .read(&name, 16 << 20)
            .expect("zip read")
            .expect("entry present");
        assert!(
            out.insert(name.clone(), b).is_none(),
            "duplicate part {name}"
        );
    }
    out
}

fn rels(list: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, ty, target) in list {
        s.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#
        ));
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

/// Package with a body, a document relationship to an unmodelled part, and an explicit
/// content-type override for it. Mirrors the shape Word leaves for extension parts.
fn unknown_part_package() -> (Vec<u8>, &'static [u8]) {
    let unknown: &'static [u8] = br#"<x:thing xmlns:x="urn:example:future"/>"#;
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/unknownPart.xml" ContentType="application/x-unknown+xml"/></Types>"#
    );
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}"><w:body><w:p><w:r><w:t>Body text</w:t></w:r></w:p></w:body></w:document>"#
    );
    let root = rels(&[(
        "rIdMain",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
        "word/document.xml",
    )]);
    let doc_rels = rels(&[("rId4", "urn:example:future-relationship", "unknownPart.xml")]);
    let bytes = zip(&[
        ("_rels/.rels", root),
        ("[Content_Types].xml", ct.into_bytes()),
        ("word/document.xml", doc.into_bytes()),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/unknownPart.xml", unknown.to_vec()),
    ]);
    (bytes, unknown)
}

fn probe_docx() {
    let mut doc = Document::from_text("Hello DOCX\nsecond paragraph");
    doc.core.title = "NKO-008 probe".into();
    let bytes = wordcraft_docx::write(&doc).expect("docx write");
    let back = wordcraft_docx::read(&bytes).expect("docx read");
    assert_eq!(
        back.plain_text(StoryRef::Body),
        "Hello DOCX\nsecond paragraph"
    );
    assert_eq!(back.core.title, "NKO-008 probe");
    // A second save must remain stable and readable.
    let bytes2 = wordcraft_docx::write(&back).expect("docx second write");
    let back2 = wordcraft_docx::read(&bytes2).expect("docx second read");
    assert_eq!(
        back2.plain_text(StoryRef::Body),
        "Hello DOCX\nsecond paragraph"
    );
    let report = wordcraft_validate::validate_bytes(&bytes);
    println!(
        "docx-basic: bytes={} validate={:?} checks={}",
        bytes.len(),
        report.verdict,
        report.checks_run.len()
    );
}

fn probe_docx_unknown_part() {
    let (bytes, unknown) = unknown_part_package();
    let doc = wordcraft_docx::read(&bytes).expect("docx read with unknown part");
    let files = unzip(&wordcraft_docx::write(&doc).expect("docx write after unknown part"));
    assert_eq!(
        files.get("word/unknownPart.xml").map(Vec::as_slice),
        Some(unknown)
    );
    let doc_rels = String::from_utf8(files["word/_rels/document.xml.rels"].clone()).unwrap();
    assert!(
        doc_rels.contains("urn:example:future-relationship"),
        "{doc_rels}"
    );
    assert!(
        doc_rels.contains(r#"Target="unknownPart.xml""#),
        "{doc_rels}"
    );
    let ct = String::from_utf8(files["[Content_Types].xml"].clone()).unwrap();
    assert!(ct.contains(r#"PartName="/word/unknownPart.xml""#), "{ct}");
    // Saved again: still one copy and still verbatim.
    let again = unzip(
        &wordcraft_docx::write(
            &wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap(),
        )
        .unwrap(),
    );
    assert_eq!(
        again.get("word/unknownPart.xml").map(Vec::as_slice),
        Some(unknown)
    );
    println!("docx-unknown-part: preserved verbatim via rels+content-type over two saves");
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn spike_root() -> PathBuf {
    manifest_dir().parent().map(Path::to_path_buf).unwrap_or_else(manifest_dir)
}

fn evidence_dir() -> PathBuf {
    std::env::var_os("NKO_WORDCRAFT_EVIDENCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| spike_root().join("evidence"))
}

fn samples_dir() -> PathBuf {
    std::env::var_os("NKO_WORDCRAFT_SAMPLES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| spike_root().join("samples"))
}

fn write_text_evidence(name: &str, text: &str) {
    let dir = evidence_dir().join("wordcraft-text");
    fs::create_dir_all(&dir).expect("create wordcraft-text evidence dir");
    fs::write(dir.join(format!("{name}.txt")), text).expect("write wordcraft text evidence");
}

fn body_stats(doc: &Document) -> (usize, usize, usize, usize) {
    let paras = doc.body.iter().filter(|b| b.as_para().is_some()).count();
    let tables = doc.body.iter().filter(|b| b.as_table().is_some()).count();
    (paras, tables, doc.media.len(), doc.passthrough.len())
}

/// Compare package parts, ignoring directory entries. Returns exact/changed/dropped/added lists.
fn compare_parts(
    input: &BTreeMap<String, Vec<u8>>,
    output: &BTreeMap<String, Vec<u8>>,
) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let mut exact = Vec::new();
    let mut changed = Vec::new();
    let mut dropped = Vec::new();
    let mut added = Vec::new();
    for (name, bytes) in input {
        if name.ends_with('/') {
            continue;
        }
        match output.get(name) {
            Some(out) if out == bytes => exact.push(name.clone()),
            Some(_) => changed.push(name.clone()),
            None => dropped.push(name.clone()),
        }
    }
    for name in output.keys() {
        if !name.ends_with('/') && !input.contains_key(name) {
            added.push(name.clone());
        }
    }
    (exact, changed, dropped, added)
}

fn join_names(v: &[String]) -> String {
    if v.is_empty() {
        "-".to_string()
    } else {
        v.join(",")
    }
}

struct SampleRow {
    file: String,
    kind: String,
    bytes: usize,
    import: String,
    paragraphs: String,
    tables: String,
    media: String,
    passthrough: String,
    text_chars: String,
    export: String,
    roundtrip: String,
    validate: String,
    validate_input: String,
    exact: String,
    changed: String,
    dropped: String,
    added: String,
    customxml_exact: String,
    customxml_total: usize,
    note: String,
}

impl SampleRow {
    fn tsv(&self) -> String {
        [
            self.file.clone(),
            self.kind.clone(),
            self.bytes.to_string(),
            self.import.clone(),
            self.paragraphs.clone(),
            self.tables.clone(),
            self.media.clone(),
            self.passthrough.clone(),
            self.text_chars.clone(),
            self.export.clone(),
            self.roundtrip.clone(),
            self.validate.clone(),
            self.validate_input.clone(),
            self.exact.clone(),
            self.changed.clone(),
            self.dropped.clone(),
            self.added.clone(),
            self.customxml_exact.clone(),
            self.customxml_total.to_string(),
            self.note.clone(),
        ]
        .join("\t")
    }
}

fn probe_external_samples() -> (usize, usize) {
    let samples = samples_dir();
    let mut entries: Vec<_> = fs::read_dir(&samples)
        .expect("samples directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "docx" | "odt" | "doc"))
        })
        .collect();
    entries.sort();

    let mut rows = Vec::new();
    let mut validate_findings = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;

    for path in entries {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bytes = fs::read(&path).expect("read sample");
        let mut row = SampleRow {
            file: file.clone(),
            kind: ext.clone(),
            bytes: bytes.len(),
            import: "-".into(),
            paragraphs: "-".into(),
            tables: "-".into(),
            media: "-".into(),
            passthrough: "-".into(),
            text_chars: "-".into(),
            export: "-".into(),
            roundtrip: "-".into(),
            validate: "-".into(),
            validate_input: "-".into(),
            exact: "-".into(),
            changed: "-".into(),
            dropped: "-".into(),
            added: "-".into(),
            customxml_exact: "-".into(),
            customxml_total: 0,
            note: String::new(),
        };

        match ext.as_str() {
            "docx" => match wordcraft_docx::read(&bytes) {
                Err(e) => {
                    row.import = format!("err:{e}");
                    row.note = "import rejected".into();
                    failed += 1;
                }
                Ok(doc) => {
                    row.import = "ok".into();
                    let input_report = wordcraft_validate::validate_bytes(&bytes);
                    row.validate_input = format!("{:?}", input_report.verdict);
                    let text = doc.plain_text(StoryRef::Body);
                    let (paras, tables, media, passthrough) = body_stats(&doc);
                    row.paragraphs = paras.to_string();
                    row.tables = tables.to_string();
                    row.media = media.to_string();
                    row.passthrough = passthrough.to_string();
                    row.text_chars = text.chars().count().to_string();
                    write_text_evidence(&stem, &text);

                    match wordcraft_docx::write(&doc) {
                        Err(e) => {
                            row.export = format!("err:{e}");
                            failed += 1;
                        }
                        Ok(saved) => {
                            row.export = format!("ok:{}", saved.len());
                            let roundtrip_dir = evidence_dir().join("roundtrip");
                            fs::create_dir_all(&roundtrip_dir).expect("create roundtrip docx evidence dir");
                            fs::write(roundtrip_dir.join(&file), &saved)
                                .expect("write roundtrip docx evidence");
                            match wordcraft_docx::read(&saved) {
                                Err(e) => {
                                    row.roundtrip = format!("read-err:{e}");
                                    failed += 1;
                                }
                                Ok(back) => {
                                    let back_text = back.plain_text(StoryRef::Body);
                                    if back_text == text {
                                        row.roundtrip = "text-equal".into();
                                    } else {
                                        row.roundtrip = format!(
                                            "text-diff({}->{} chars)",
                                            text.chars().count(),
                                            back_text.chars().count()
                                        );
                                        failed += 1;
                                    }
                                }
                            }
                            let report = wordcraft_validate::validate_bytes(&saved);
                            row.validate = format!("{:?}", report.verdict);
                            for f in report.findings.iter() {
                                validate_findings.push(format!(
                                    "{file}\t{}\t{:?}\t{}\t{}",
                                    f.rule,
                                    f.severity,
                                    f.part.as_deref().unwrap_or("-"),
                                    f.message
                                ));
                            }
                            let input_parts = unzip(&bytes);
                            let output_parts = unzip(&saved);
                            let (exact, changed, dropped, added) =
                                compare_parts(&input_parts, &output_parts);
                            let customxml: Vec<&String> = input_parts
                                .keys()
                                .filter(|n| n.starts_with("customXml/") && !n.ends_with('/'))
                                .collect();
                            let cx_ok = customxml
                                .iter()
                                .filter(|n| output_parts.get(**n) == input_parts.get(**n))
                                .count();
                            row.customxml_total = customxml.len();
                            row.customxml_exact = format!("{cx_ok}/{}", customxml.len());
                            row.exact = format!("{}:{}", exact.len(), join_names(&exact));
                            row.changed = format!("{}:{}", changed.len(), join_names(&changed));
                            row.dropped = format!("{}:{}", dropped.len(), join_names(&dropped));
                            row.added = format!("{}:{}", added.len(), join_names(&added));
                            if cx_ok != customxml.len() {
                                row.note = format!(
                                    "customXml changed/dropped ({cx_ok}/{} exact)",
                                    customxml.len()
                                );
                            }
                        }
                    }
                    passed += 1;
                }
            },
            "odt" => {
                let imported = wordcraft_formats::import("odt", &bytes);
                match imported {
                    None => {
                        row.import = "err:no-handler".into();
                        failed += 1;
                    }
                    Some(Err(e)) => {
                        row.import = format!("err:{e}");
                        row.note = "import rejected".into();
                        failed += 1;
                    }
                    Some(Ok(doc)) => {
                        row.import = "ok".into();
                        let text = doc.plain_text(StoryRef::Body);
                        let (paras, tables, media, passthrough) = body_stats(&doc);
                        row.paragraphs = paras.to_string();
                        row.tables = tables.to_string();
                        row.media = media.to_string();
                        row.passthrough = passthrough.to_string();
                        row.text_chars = text.chars().count().to_string();
                        write_text_evidence(&stem, &text);
                        match wordcraft_formats::export("odt", &doc) {
                            None => {
                                row.export = "err:no-handler".into();
                                failed += 1;
                            }
                            Some(Err(e)) => {
                                row.export = format!("err:{e}");
                                failed += 1;
                            }
                            Some(Ok(saved)) => {
                                row.export = format!("ok:{}", saved.len());
                                let roundtrip_dir = evidence_dir().join("roundtrip");
                                fs::create_dir_all(&roundtrip_dir)
                                    .expect("create roundtrip odt evidence dir");
                                fs::write(roundtrip_dir.join(&file), &saved)
                                    .expect("write roundtrip odt evidence");
                                match wordcraft_formats::import("odt", &saved) {
                                    Some(Ok(back)) => {
                                        let back_text = back.plain_text(StoryRef::Body);
                                        if back_text == text {
                                            row.roundtrip = "text-equal".into();
                                        } else {
                                            row.roundtrip = format!(
                                                "text-diff({}->{} chars)",
                                                text.chars().count(),
                                                back_text.chars().count()
                                            );
                                            failed += 1;
                                        }
                                    }
                                    Some(Err(e)) => {
                                        row.roundtrip = format!("import-err:{e}");
                                        failed += 1;
                                    }
                                    None => {
                                        row.roundtrip = "import-err:no-handler".into();
                                        failed += 1;
                                    }
                                }
                                passed += 1;
                            }
                        }
                    }
                }
            }
            "doc" => match wordcraft_docbin::read(&bytes) {
                Err(e) => {
                    row.import = format!("err:{e}");
                    row.note = "legacy DOC rejected".into();
                    failed += 1;
                }
                Ok(doc) => {
                    row.import = "ok".into();
                    let text = doc.plain_text(StoryRef::Body);
                    let (paras, tables, media, passthrough) = body_stats(&doc);
                    row.paragraphs = paras.to_string();
                    row.tables = tables.to_string();
                    row.media = media.to_string();
                    row.passthrough = passthrough.to_string();
                    row.text_chars = text.chars().count().to_string();
                    write_text_evidence(&stem, &text);
                    row.note = "import only (no legacy DOC writer)".into();
                    passed += 1;
                }
            },
            _ => {}
        }

        println!(
            "external: file={} kind={} bytes={} import={} paras={} tables={} media={} passthrough={} chars={} export={} roundtrip={} validate_in={} validate_out={} exact={} changed={} dropped={} added={} customXml={} note={}",
            row.file,
            row.kind,
            row.bytes,
            row.import,
            row.paragraphs,
            row.tables,
            row.media,
            row.passthrough,
            row.text_chars,
            row.export,
            row.roundtrip,
            row.validate_input,
            row.validate,
            row.exact,
            row.changed,
            row.dropped,
            row.added,
            row.customxml_exact,
            row.note
        );
        rows.push(row);
    }

    let evidence_dir = evidence_dir();
    fs::create_dir_all(&evidence_dir).expect("create evidence dir");
    let header = "file\tkind\tbytes\timport\tparagraphs\ttables\tmedia\tpassthrough\ttext_chars\texport\troundtrip\tvalidate_in\tvalidate_out\texact_parts\tchanged_parts\tdropped_parts\tadded_parts\tcustomxml_exact\tcustomxml_total\tnote";
    let mut tsv = String::from(header);
    tsv.push('\n');
    for row in &rows {
        tsv.push_str(&row.tsv());
        tsv.push('\n');
    }
    fs::write(evidence_dir.join("external-samples.tsv"), tsv)
        .expect("write evidence/external-samples.tsv");
    let mut vf = String::from("file\trule\tseverity\tpart\tmessage\n");
    for line in &validate_findings {
        vf.push_str(line);
        vf.push('\n');
    }
    fs::write(evidence_dir.join("validate-findings.tsv"), vf)
        .expect("write evidence/validate-findings.tsv");
    println!(
        "external-samples: passed={passed} failed={failed} rows={} validate_findings={}",
        rows.len(),
        validate_findings.len()
    );
    (passed, failed)
}

fn styled_document() -> Document {
    let mut doc = Document::new();
    let heading =
        Paragraph::with_text("Wordcraft Styled Heading", CharProps::default()).styled("Heading1");
    let mut body = Paragraph::new();
    for (text, props) in [
        ("Plain body text with ", CharProps::default()),
        (
            "bold run",
            CharProps {
                bold: Some(true),
                size: Some(14.0),
                ..Default::default()
            },
        ),
        (" and ", CharProps::default()),
        (
            "italic run",
            CharProps {
                italic: Some(true),
                ..Default::default()
            },
        ),
        (".", CharProps::default()),
    ] {
        let off = body.len();
        body.insert_text(off, text, &props).expect("insert text");
    }
    let mut centered = Paragraph::with_text(
        "Centered colored line",
        CharProps {
            bold: Some(true),
            color: Some(TextColor::Rgb(Rgb(0xC0, 0x00, 0x00))),
            ..Default::default()
        },
    );
    centered.props = ParaProps {
        align: Some(Align::Center),
        ..Default::default()
    };
    doc.body = vec![para_block(heading), para_block(body), para_block(centered)];
    doc.core.title = "NKO-008 Wordcraft styled probe".into();
    doc.core.creator = "NekoOffice NKO-008 spike".into();
    doc
}

fn probe_generated_styled() {
    let doc = styled_document();
    let text = doc.plain_text(StoryRef::Body);
    assert_eq!(
        text,
        "Wordcraft Styled Heading\nPlain body text with bold run and italic run.\nCentered colored line"
    );
    write_text_evidence("wordcraft-styled", &text);
    let out_dir = evidence_dir().join("generated");
    fs::create_dir_all(&out_dir).expect("create generated evidence dir");
    let docx = wordcraft_docx::write(&doc).expect("styled docx write");
    fs::write(out_dir.join("wordcraft-styled.docx"), &docx).expect("write styled docx");
    let odt = wordcraft_formats::export("odt", &doc)
        .expect("odt handler")
        .expect("styled odt export");
    fs::write(out_dir.join("wordcraft-styled.odt"), &odt).expect("write styled odt");
    // Internal readback before the independent LibreOffice check.
    assert_eq!(
        wordcraft_docx::read(&docx)
            .expect("docx readback")
            .plain_text(StoryRef::Body),
        text
    );
    assert_eq!(
        wordcraft_formats::import("odt", &odt)
            .expect("odt handler")
            .expect("odt readback")
            .plain_text(StoryRef::Body),
        text
    );
    let report = wordcraft_validate::validate_bytes(&docx);
    println!(
        "generated-styled: docx_bytes={} odt_bytes={} validate={:?} text={:?}",
        docx.len(),
        odt.len(),
        report.verdict,
        text
    );
}

fn probe_odt() {
    let mut doc = Document::from_text("Hello ODT\nsecond paragraph");
    doc.core.title = "NKO-008 ODT".into();
    let bytes = wordcraft_formats::export("odt", &doc)
        .expect("odt handler")
        .expect("odt export");
    assert!(bytes.starts_with(b"PK"), "ODT is a zip package");
    assert_eq!(
        bytes.get(30..38),
        Some(&b"mimetype"[..]),
        "mimetype must be first"
    );
    let back = wordcraft_formats::import("odt", &bytes)
        .expect("odt handler")
        .expect("odt import");
    assert_eq!(
        back.plain_text(StoryRef::Body),
        "Hello ODT\nsecond paragraph"
    );
    assert_eq!(back.core.title, "NKO-008 ODT");
    // Flat ODT export/import shares the model path.
    let flat = wordcraft_formats::export("fodt", &doc)
        .expect("fodt handler")
        .expect("fodt export");
    let back_flat = wordcraft_formats::import("fodt", &flat)
        .expect("fodt handler")
        .expect("fodt import");
    assert_eq!(
        back_flat.plain_text(StoryRef::Body),
        "Hello ODT\nsecond paragraph"
    );
    println!(
        "odt: packaged={} flat={} round-trip text preserved",
        bytes.len(),
        flat.len()
    );
}

/// Focused regression checks for the ODT kept-markup bridge repair: fdo60842's typed table
/// cells and tdf112123's empty live date field.
fn probe_patched_odt() {
    let dir = evidence_dir();
    fs::create_dir_all(&dir).expect("create evidence dir");
    let mut report = String::new();

    let fdo = fs::read(samples_dir().join("fdo60842.odt")).expect("read fdo60842.odt");
    let imported = wordcraft_formats::import("odt", &fdo)
        .expect("odt handler")
        .expect("fdo60842 import");
    let saved = wordcraft_formats::export("odt", &imported)
        .expect("odt handler")
        .expect("fdo60842 export");
    let out_parts = unzip(&saved);
    let content = String::from_utf8(out_parts["content.xml"].clone()).expect("content.xml utf8");
    let required = [
        r#"office:value-type="date""#,
        r#"office:date-value="2012-02-18T00:00:00.0Z""#,
        r#"office:date-value="2012-04-01T00:00:00.0Z""#,
        r#"office:date-value="2012-03-25T00:00:00.0Z""#,
        r#"office:date-value="2012-03-28T00:00:00.0Z""#,
        r#"office:value-type="float""#,
        r#"office:value="500000.00""#,
        r#"office:string-value="USD""#,
        r#"style:data-style-name="N10030""#,
        r#"style:data-style-name="N10004""#,
        r#"style:data-style-name="N10100""#,
    ];
    for needle in required {
        let ok = content.contains(needle);
        assert!(ok, "fdo60842 roundtrip lost {needle}: {content}");
        report.push_str(&format!("fdo60842\tcontains\t{needle}\ttrue\n"));
    }
    let date_values = content.matches(r#"office:date-value="2012-"#).count();
    let float_values = content.matches(r#"office:value="500000.00""#).count();
    report.push_str(&format!("fdo60842\tdate-value-count\t{date_values}\n"));
    report.push_str(&format!("fdo60842\tfloat-value-count\t{float_values}\n"));
    assert_eq!(date_values, 4, "four date values must round-trip: {content}");
    assert_eq!(float_values, 2, "two float values must round-trip: {content}");
    let wc_text = imported.plain_text(StoryRef::Body);
    report.push_str(&format!(
        "fdo60842\twordcraft-plain-text\t{}\n",
        wc_text.replace('\t', "\\t")
    ));

    let date = fs::read(samples_dir().join("tdf112123.odt")).expect("read tdf112123.odt");
    let imported_date = wordcraft_formats::import("odt", &date)
        .expect("odt handler")
        .expect("tdf112123 import");
    let saved_date = wordcraft_formats::export("odt", &imported_date)
        .expect("odt handler")
        .expect("tdf112123 export");
    let out_date_parts = unzip(&saved_date);
    let date_content =
        String::from_utf8(out_date_parts["content.xml"].clone()).expect("content.xml utf8");
    let has_date = date_content.contains("<text:date");
    assert!(has_date, "tdf112123 roundtrip lost text:date: {date_content}");
    let raw_empty_style = date_content.contains(r#"<text:date style:data-style-name=""/>"#);
    report.push_str(&format!("tdf112123\tcontains-text-date\t{has_date}\n"));
    report.push_str(&format!(
        "tdf112123\traw-empty-date-style-preserved\t{raw_empty_style}\n"
    ));
    report.push_str(&format!(
        "tdf112123\twordcraft-plain-text-chars\t{}\n",
        imported_date.plain_text(StoryRef::Body).chars().count()
    ));
    println!(
        "patched-odt: fdo60842 date_values={date_values} float_values={float_values} \
         tdf112123 has_date={has_date} raw_empty_style={raw_empty_style}"
    );
    fs::write(dir.join("patched-odt-checks.tsv"), report).expect("write patched-odt-checks.tsv");
}

// Minimal Word 97-2003 [MS-DOC] fixture builder, following the shape used by the crate's
// own synthetic tests (cfb container + FIB + Clx/piece table).
const TEXT_FC: u32 = 0x600;
const CLX_AT: u32 = 0x40;

fn cfb_file(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut comp = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).expect("cfb create");
    for (name, data) in streams {
        let mut s = comp.create_stream(format!("/{name}")).expect("cfb stream");
        s.write_all(data).expect("cfb write");
    }
    comp.into_inner().into_inner()
}

fn fib_bytes(ccp_text: u32, pairs: &[(usize, u32, u32)]) -> Vec<u8> {
    let mut v = vec![0u8; 0x9A + 0x5D * 8 + 2];
    let put16 =
        |v: &mut Vec<u8>, at: usize, x: u16| v[at..at + 2].copy_from_slice(&x.to_le_bytes());
    let put32 =
        |v: &mut Vec<u8>, at: usize, x: u32| v[at..at + 4].copy_from_slice(&x.to_le_bytes());
    put16(&mut v, 0x00, 0xA5EC);
    put16(&mut v, 0x02, 0x00C1);
    put16(&mut v, 0x0A, 0x1000);
    put16(&mut v, 0x0C, 0x00BF);
    put16(&mut v, 0x20, 0x000E);
    put16(&mut v, 0x3E, 0x0016);
    put32(&mut v, 0x40, 0x1000);
    put32(&mut v, 0x4C, ccp_text);
    put16(&mut v, 0x98, 0x005D);
    for (i, fc, lcb) in pairs {
        put32(&mut v, 0x9A + i * 8, *fc);
        put32(&mut v, 0x9A + i * 8 + 4, *lcb);
    }
    v
}

fn doc_fixture(compressed: bool, text: &str) -> Vec<u8> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len() as u32;
    let fc = if compressed { 2 * TEXT_FC } else { TEXT_FC };
    let fc_raw = if compressed { fc | 0x4000_0000 } else { fc };
    let mut plc = Vec::new();
    plc.extend_from_slice(&0u32.to_le_bytes());
    plc.extend_from_slice(&n.to_le_bytes());
    plc.extend_from_slice(&[0, 0]);
    plc.extend_from_slice(&fc_raw.to_le_bytes());
    plc.extend_from_slice(&0u16.to_le_bytes());
    let mut clx = vec![0x02u8];
    clx.extend_from_slice(&(plc.len() as u32).to_le_bytes());
    clx.extend_from_slice(&plc);
    let mut table = vec![0u8; CLX_AT as usize];
    table.extend_from_slice(&clx);
    let mut word = vec![0u8; TEXT_FC as usize];
    if compressed {
        word.extend(text.chars().map(|c| c as u8));
    } else {
        for c in text.chars() {
            word.extend_from_slice(&(c as u16).to_le_bytes());
        }
    }
    let fib = fib_bytes(n, &[(33, CLX_AT, clx.len() as u32)]);
    word[..fib.len()].copy_from_slice(&fib);
    cfb_file(&[("WordDocument", &word), ("0Table", &table)])
}

fn body_texts(doc: &Document) -> Vec<String> {
    doc.body
        .iter()
        .filter_map(|b| b.as_para().map(|p| p.text.clone()))
        .collect()
}

fn probe_legacy_doc() {
    let cases = [
        (true, "Hello\rworld", vec!["Hello", "world"]),
        (false, "日本語\rtext", vec!["日本語", "text"]),
    ];
    let expected_texts: Vec<_> = cases.iter().map(|c| c.2.clone()).collect();
    for ((compressed, text, expected), _) in cases.iter().zip(expected_texts.iter()) {
        let bytes = doc_fixture(*compressed, text);
        let doc = wordcraft_docbin::read(&bytes).expect("doc read");
        assert_eq!(body_texts(&doc), *expected);
        assert!(!wordcraft_docbin::is_encrypted(&bytes));
    }
    assert!(
        wordcraft_docbin::read(&[0u8; 64]).is_err(),
        "non-CFB input is an error"
    );
    println!("legacy-doc: compressed+UTF-16 read; non-CFB rejected as error");
}

fn probe_pagination() {
    assert!(
        wordcraft_fonts::FontDb::init_test_fonts(),
        "pinned test fonts initialize"
    );
    let text = "Pagination probe paragraph with enough words to wrap across a line.\n".repeat(160);
    let doc = Document::from_text(&text);
    let mut cache = wordcraft_layout::LayoutCache::new();
    let out = wordcraft_layout::layout(
        &doc,
        &mut cache,
        &wordcraft_layout::LayoutOptions::default(),
    );
    assert!(
        out.pages.len() >= 2,
        "expected multiple pages, got {}",
        out.pages.len()
    );
    let body_pages = out.pages.iter().filter(|p| !p.items.is_empty()).count();
    assert!(
        body_pages >= 2,
        "expected body content on multiple pages, got {body_pages}"
    );
    let laid_out = out.pages.len();
    let ms = out.ms;
    // Same document through the cache is deterministic in page count.
    let out2 = wordcraft_layout::layout(
        &doc,
        &mut cache,
        &wordcraft_layout::LayoutOptions::default(),
    );
    assert_eq!(out2.pages.len(), laid_out);
    println!("pagination: pages={laid_out} body_pages={body_pages} ms={ms:.2}");
}

fn normalize_ws(s: &str) -> String {
    s.trim_start_matches('\u{feff}')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Post-LibreOffice phase: read back the cross-format files LO produced from the generated
/// Wordcraft DOCX/ODT and compare their text with Wordcraft's expectation.
fn probe_lo_cross() {
    let cross = evidence_dir().join("lo/cross");
    if !cross.exists() {
        println!("lo-cross: skipped (no evidence/lo/cross yet)");
        return;
    }
    let expected =
        fs::read_to_string(evidence_dir().join("wordcraft-text/wordcraft-styled.txt"))
            .unwrap_or_default();
    let mut files = Vec::new();
    walk_files(&cross, &mut files);
    files.sort();
    let mut rows = vec![
        "file\tkind\tbytes\timport\ttext_equal_exact\ttext_equal_normalized\tvalidate\tchars"
            .to_string(),
    ];
    for path in files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "docx" | "odt") {
            continue;
        }
        let bytes = fs::read(&path).expect("read LO cross file");
        let rel = path
            .strip_prefix(&cross)
            .unwrap_or(&path)
            .display()
            .to_string();
        match ext.as_str() {
            "docx" => match wordcraft_docx::read(&bytes) {
                Err(e) => {
                    println!(
                        "lo-cross: file={rel} kind=docx bytes={} import=err:{e}",
                        bytes.len()
                    );
                }
                Ok(doc) => {
                    let text = doc.plain_text(StoryRef::Body);
                    let report = wordcraft_validate::validate_bytes(&bytes);
                    let exact = text == expected;
                    let norm = normalize_ws(&text) == normalize_ws(&expected);
                    println!(
                        "lo-cross: file={rel} kind=docx bytes={} import=ok exact={exact} normalized={norm} validate={:?} chars={}",
                        bytes.len(),
                        report.verdict,
                        text.chars().count()
                    );
                    rows.push(format!(
                        "{rel}\tdocx\t{}\tok\t{exact}\t{norm}\t{:?}\t{}",
                        bytes.len(),
                        report.verdict,
                        text.chars().count()
                    ));
                }
            },
            "odt" => match wordcraft_formats::import("odt", &bytes) {
                Some(Ok(doc)) => {
                    let text = doc.plain_text(StoryRef::Body);
                    let exact = text == expected;
                    let norm = normalize_ws(&text) == normalize_ws(&expected);
                    println!(
                        "lo-cross: file={rel} kind=odt bytes={} import=ok exact={exact} normalized={norm} validate=- chars={}",
                        bytes.len(),
                        text.chars().count()
                    );
                    rows.push(format!(
                        "{rel}\todt\t{}\tok\t{exact}\t{norm}\t-\t{}",
                        bytes.len(),
                        text.chars().count()
                    ));
                }
                Some(Err(e)) => {
                    println!(
                        "lo-cross: file={rel} kind=odt bytes={} import=err:{e}",
                        bytes.len()
                    );
                }
                None => {
                    println!(
                        "lo-cross: file={rel} kind=odt bytes={} import=err:no-handler",
                        bytes.len()
                    );
                }
            },
            _ => {}
        }
    }
    let mut out = rows.join("\n");
    out.push('\n');
    fs::write(evidence_dir().join("lo-cross-readback.tsv"), out)
        .expect("write lo-cross-readback.tsv");
}

fn main() {
    probe_docx();
    probe_docx_unknown_part();
    probe_odt();
    probe_patched_odt();
    probe_legacy_doc();
    probe_pagination();
    probe_generated_styled();
    let (passed, failed) = probe_external_samples();
    probe_lo_cross();
    let bad = wordcraft_docx::read(&[0u8; 32]);
    assert!(bad.is_err(), "malformed docx is an error");
    println!("external-samples-summary: passed={passed} failed={failed}");
    println!("all wordcraft probes passed");
}
