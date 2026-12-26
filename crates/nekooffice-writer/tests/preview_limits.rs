use nekooffice_writer::{
    DocFileFormat, WordcraftCodec, WriterCodecError, WriterCodecPort, preflight_zip,
};
use wordcraft_doc::Document;

fn zip_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = craft_zip::Writer::new();
    for (name, data) in entries {
        writer
            .add(name, data, craft_zip::Compression::Deflated)
            .expect("add test zip entry");
    }
    writer.finish().expect("finish test zip")
}

fn central_offsets(bytes: &[u8]) -> Vec<usize> {
    bytes
        .windows(4)
        .enumerate()
        .filter_map(|(index, window)| (window == b"PK\x01\x02").then_some(index))
        .collect()
}

fn eocd_offset(bytes: &[u8]) -> usize {
    bytes
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")
        .expect("EOCD")
}

fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn large_declared_entry(leading: u8) -> Vec<u8> {
    let mut bytes = zip_entries(&[("xword/document.xml", b"x")]);
    let header = central_offsets(&bytes)[0];
    let name_at = header + 46;
    bytes[name_at] = leading;
    put_u32(&mut bytes, header + 24, 64 * 1024 * 1024 + 1);
    bytes
}

#[test]
fn preflight_accepts_normal_and_empty_zip() {
    let empty = craft_zip::Writer::new().finish().expect("empty zip");
    assert_eq!(preflight_zip(&empty), Ok(()));
    let normal = zip_entries(&[("word/document.xml", b"<w:document/>")]);
    assert_eq!(preflight_zip(&normal), Ok(()));
    let mut leading = zip_entries(&[("xword/document.xml", b"<w:document/>")]);
    let header = central_offsets(&leading)[0];
    leading[header + 46] = b'/';
    assert_eq!(preflight_zip(&leading), Ok(()));
    let mut backslash = zip_entries(&[("xdocProps/core.xml", b"<cp:coreProperties/>")]);
    let header = central_offsets(&backslash)[0];
    backslash[header + 46] = b'\\';
    assert_eq!(preflight_zip(&backslash), Ok(()));
}

#[test]
fn preflight_accepts_twenty_thousand_entries() {
    let mut writer = craft_zip::Writer::new();
    for index in 0..20_000u32 {
        writer
            .add(&format!("e{index:05}"), b"", craft_zip::Compression::Stored)
            .expect("add entry");
    }
    let bytes = writer.finish().expect("finish 20k zip");
    assert_eq!(preflight_zip(&bytes), Ok(()));
}

#[test]
fn preflight_rejects_declared_entry_limit_even_with_leading_separator() {
    assert_eq!(
        preflight_zip(&large_declared_entry(b'/')),
        Err(WriterCodecError::TooLarge)
    );
    assert_eq!(
        preflight_zip(&large_declared_entry(b'\\')),
        Err(WriterCodecError::TooLarge)
    );
}

#[test]
fn preflight_rejects_total_declared_and_overflow_bounds() {
    let mut bytes = zip_entries(&[("a", b"1"), ("b", b"2")]);
    for header in central_offsets(&bytes) {
        put_u32(&mut bytes, header + 24, 40 * 1024 * 1024);
    }
    assert_eq!(preflight_zip(&bytes), Err(WriterCodecError::TooLarge));

    let mut single = zip_entries(&[("a", b"1")]);
    let header = central_offsets(&single)[0];
    put_u32(&mut single, header + 24, 64 * 1024 * 1024 + 1);
    assert_eq!(preflight_zip(&single), Err(WriterCodecError::TooLarge));
}

#[test]
fn preflight_rejects_entry_count_central_directory_and_name_limits() {
    let mut too_many = craft_zip::Writer::new().finish().expect("empty zip");
    let eocd = eocd_offset(&too_many);
    put_u16(&mut too_many, eocd + 8, 20_001);
    put_u16(&mut too_many, eocd + 10, 20_001);
    assert_eq!(preflight_zip(&too_many), Err(WriterCodecError::TooLarge));

    let mut central_too_large = craft_zip::Writer::new().finish().expect("empty zip");
    let eocd = eocd_offset(&central_too_large);
    put_u32(&mut central_too_large, eocd + 12, 8_388_609);
    assert_eq!(
        preflight_zip(&central_too_large),
        Err(WriterCodecError::TooLarge)
    );

    let long_name = "a".repeat(513);
    let long_zip = zip_entries(&[(long_name.as_str(), b"x")]);
    assert_eq!(preflight_zip(&long_zip), Err(WriterCodecError::TooLarge));
}

#[test]
fn preflight_rejects_ambiguous_eocd_and_missing_end_record() {
    let mut bytes = craft_zip::Writer::new().finish().expect("empty zip");
    let eocd = eocd_offset(&bytes);
    let mut second = bytes[eocd..eocd + 22].to_vec();
    put_u16(&mut bytes, eocd + 20, 22);
    put_u16(&mut second, 20, 0);
    bytes.extend_from_slice(&second);
    assert_eq!(
        preflight_zip(&bytes),
        Err(WriterCodecError::InvalidDocument)
    );

    assert_eq!(
        preflight_zip(b"not a zip"),
        Err(WriterCodecError::InvalidDocument)
    );
}

#[test]
fn preflight_rejects_non_utf8_traversal_and_virtual_duplicates() {
    let mut non_utf8 = zip_entries(&[("ab", b"1")]);
    let header = central_offsets(&non_utf8)[0];
    non_utf8[header + 46] = 0xFF;
    assert_eq!(
        preflight_zip(&non_utf8),
        Err(WriterCodecError::InvalidDocument)
    );

    let mut traversal = zip_entries(&[("ab", b"1")]);
    let header = central_offsets(&traversal)[0];
    traversal[header + 46] = b'.';
    traversal[header + 47] = b'.';
    assert_eq!(
        preflight_zip(&traversal),
        Err(WriterCodecError::InvalidDocument)
    );

    let mut duplicate = zip_entries(&[("a", b"1"), ("aa", b"2")]);
    let headers = central_offsets(&duplicate);
    let second = headers[1];
    duplicate[second + 46] = b'/';
    assert_eq!(
        preflight_zip(&duplicate),
        Err(WriterCodecError::InvalidDocument)
    );
}

fn docx_package(document: &str) -> Vec<u8> {
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    zip_entries(&[
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
    ])
}

fn minimal_docx(body: &str) -> Vec<u8> {
    docx_package(&format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    ))
}

fn minimal_odt(content: &str) -> Vec<u8> {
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
    writer.finish().expect("odt zip")
}

const OLE_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

fn ole_prefixed(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(OLE_MAGIC.len() + bytes.len());
    out.extend_from_slice(&OLE_MAGIC);
    out.extend_from_slice(bytes);
    out
}

#[test]
fn docx_xml_element_and_attribute_limits_are_finite_errors() {
    // craft-docx caps attributes per start tag at 1024; the mandatory xmlns:w
    // declaration counts as one attribute in craft-xml.
    let with_root_attrs = |extra: usize| {
        let attrs = (0..extra)
            .map(|index| format!(" a{index}=\"v\""))
            .collect::<String>();
        docx_package(&format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"{attrs}><w:body><w:p><w:r><w:t>VISIBLE</w:t></w:r></w:p></w:body></w:document>"#
        ))
    };
    let accepted = WordcraftCodec
        .preview(DocFileFormat::Docx, &with_root_attrs(1023), 100)
        .expect("1024 attributes total is accepted");
    assert!(accepted.text.contains("VISIBLE"));
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Docx, &with_root_attrs(1024), 100),
        Err(WriterCodecError::InvalidDocument),
        "1025 attributes on one element is over MAX_ATTRS"
    );

    // craft-docx caps elements per parse at 8,000,000 and maps the limit to
    // DocxError::Limit -> InvalidDocument. Root + body already count, so
    // 8,000,000 empty elements crosses the cap (32 MiB XML, deflated ZIP
    // stays tiny and inside the 64 MiB declared-size preflight).
    let mut document = String::with_capacity(32_000_256);
    document.push_str(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    document.push_str(&"<a/>".repeat(8_000_000));
    document.push_str("</w:body></w:document>");
    let bytes = docx_package(&document);
    assert!(bytes.len() < nekooffice_writer::MAX_WRITER_FILE_BYTES);
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Docx, &bytes, 100),
        Err(WriterCodecError::InvalidDocument),
        "over 8,000,000 elements maps to InvalidDocument"
    );
}

#[test]
fn docx_xml_depth_limit_maps_to_invalid_document() {
    let visible = r#"<w:p><w:r><w:t>VISIBLE</w:t></w:r></w:p>"#;
    let nested = |open_depth: usize| {
        let wrappers = open_depth.saturating_sub(5);
        format!(
            r#"{visible}<w:p>{}<w:r><w:t>DEEP</w:t></w:r>{}</w:p>"#,
            "<w:x>".repeat(wrappers),
            "</w:x>".repeat(wrappers)
        )
    };
    // §4.4 wording: craft-docx configures craft-xml max_depth =
    // MAX_DEPTH + 1, so 257 open elements are accepted and 258 is the first
    // rejected depth (mapped from DocxError::Limit to InvalidDocument).
    for depth in [256usize, 257] {
        let preview = WordcraftCodec
            .preview(DocFileFormat::Docx, &minimal_docx(&nested(depth)), 100)
            .unwrap_or_else(|error| panic!("depth {depth} must be accepted: {error:?}"));
        assert!(preview.text.contains("VISIBLE"), "depth {depth}");
    }
    let over_limit = minimal_docx(&nested(258));
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Docx, &over_limit, 100),
        Err(WriterCodecError::InvalidDocument)
    );
}

#[test]
fn odt_xml_depth_512_513_and_truncated_xml_are_finite() {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0""#;
    let content = |open_depth: usize| {
        let wrappers = open_depth.saturating_sub(4);
        format!(
            r#"<office:document-content {ns} office:version="1.3"><office:body><office:text><text:p>VISIBLE{}DEEP{}</text:p></office:text></office:body></office:document-content>"#,
            "<text:span>".repeat(wrappers),
            "</text:span>".repeat(wrappers)
        )
    };
    for depth in [512usize, 513] {
        let result = WordcraftCodec.preview(DocFileFormat::Odt, &minimal_odt(&content(depth)), 100);
        match result {
            Ok(preview) => assert!(!preview.text.is_empty(), "depth {depth}"),
            Err(error) => assert_eq!(error, WriterCodecError::InvalidDocument, "depth {depth}"),
        }
    }
    let truncated =
        format!(r#"<office:document-content {ns}><office:body><office:text><text:p>VISIBLE"#);
    let result = WordcraftCodec.preview(DocFileFormat::Odt, &minimal_odt(&truncated), 100);
    assert!(matches!(
        result,
        Ok(_) | Err(WriterCodecError::InvalidDocument)
    ));
}

#[test]
fn declared_size_mismatch_is_a_finite_error() {
    let bytes = minimal_docx(r#"<w:p><w:r><w:t>VISIBLE</w:t></w:r></w:p>"#);
    let mut mismatch = bytes.clone();
    let headers = central_offsets(&mismatch);
    let document = headers
        .into_iter()
        .find(|header| &mismatch[*header + 46..*header + 46 + 17] == b"word/document.xml")
        .expect("document central header");
    let mut declared = [0u8; 4];
    declared.copy_from_slice(&mismatch[document + 24..document + 28]);
    let declared = u32::from_le_bytes(declared);
    assert!(declared > 0, "document part must declare a size");
    // An overstated size only bounds the read; an understated one makes the
    // entry overrun its declaration and the package skips the part.
    put_u32(&mut mismatch, document + 24, declared - 1);
    let result = WordcraftCodec.preview(DocFileFormat::Docx, &mismatch, 100);
    assert!(
        matches!(result, Err(WriterCodecError::InvalidDocument)),
        "{result:?}"
    );
}

#[test]
fn encrypted_zip_preflight_limits_precede_password_detection() {
    let plain =
        wordcraft_formats::odt::export(&Document::from_text("Visible text")).expect("export odt");
    let encrypted = wordcraft_formats::odt::encrypt(&plain, "secret").expect("encrypt odt");
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &encrypted, 100),
        Err(WriterCodecError::PasswordProtected)
    );

    let mut oversized = encrypted.clone();
    let headers = central_offsets(&oversized);
    assert!(!headers.is_empty());
    put_u32(&mut oversized, headers[0] + 24, 64 * 1024 * 1024 + 1);
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &oversized, 100),
        Err(WriterCodecError::TooLarge),
        "declared ZIP size limit must win before ODF password detection"
    );

    let mut invalid = encrypted.clone();
    let headers = central_offsets(&invalid);
    invalid[headers[0] + 46] = 0xFF;
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &invalid, 100),
        Err(WriterCodecError::InvalidDocument),
        "malformed ZIP name must win before ODF password detection"
    );

    let prefixed = ole_prefixed(&encrypted);
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &prefixed, 100),
        Err(WriterCodecError::InvalidDocument),
        "prefixed encrypted ODT must still fail structural preflight"
    );
    let mut prefixed_oversized = prefixed;
    let headers = central_offsets(&prefixed_oversized);
    assert!(!headers.is_empty());
    put_u32(
        &mut prefixed_oversized,
        headers[0] + 24,
        64 * 1024 * 1024 + 1,
    );
    assert_eq!(
        WordcraftCodec.preview(DocFileFormat::Odt, &prefixed_oversized, 100),
        Err(WriterCodecError::InvalidDocument),
        "prefixed ZIP must fail preflight before declared-size or password checks"
    );
}

#[test]
fn ole_magic_prefixed_zip_is_invalid_not_unchecked_for_docx_and_odt() {
    let docx = minimal_docx(r#"<w:p><w:r><w:t>VISIBLE</w:t></w:r></w:p>"#);
    let odt_content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text><text:p>ODT VISIBLE</text:p></office:text></office:body></office:document-content>"#;
    let odt = minimal_odt(odt_content);
    for (format, plain) in [(DocFileFormat::Docx, docx), (DocFileFormat::Odt, odt)] {
        let prefixed = ole_prefixed(&plain);
        assert_eq!(
            WordcraftCodec.preview(format, &prefixed, 100),
            Err(WriterCodecError::InvalidDocument),
            "{format:?} OLE-prefixed ZIP must not bypass preflight"
        );
        let mut oversized = prefixed;
        let headers = central_offsets(&oversized);
        assert!(!headers.is_empty());
        put_u32(&mut oversized, headers[0] + 24, 64 * 1024 * 1024 + 1);
        assert_eq!(
            WordcraftCodec.preview(format, &oversized, 100),
            Err(WriterCodecError::InvalidDocument),
            "{format:?} OLE-prefixed oversized ZIP fails preflight as invalid"
        );
    }
}
