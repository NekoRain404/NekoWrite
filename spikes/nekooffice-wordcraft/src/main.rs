//! NKO-008 Wordcraft probe for the fixed consumption revision.
//!
//! Exercises the UI-independent public APIs only:
//! - DOCX save → load → save (including an unmodelled part carried verbatim)
//! - ODT export → import
//! - legacy Word 97-2003 `.doc` (CFB) load, compressed and UTF-16
//! - pagination through `wordcraft-layout` with the pinned test fonts
//! - malformed inputs fail with errors rather than panics

use std::collections::BTreeMap;
use std::io::Write;

use wordcraft_doc::{Document, StoryRef};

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

fn main() {
    probe_docx();
    probe_docx_unknown_part();
    probe_odt();
    probe_legacy_doc();
    probe_pagination();
    let bad = wordcraft_docx::read(&[0u8; 32]);
    assert!(bad.is_err(), "malformed docx is an error");
    println!("all wordcraft probes passed");
}
