use std::fs;
use std::path::{Path, PathBuf};

use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterCodecError, WriterCodecPort};

/// Manual DOCX/ODT read-path whitelist, not the full Cargo.lock dependency closure.
///
/// Cargo.lock also links crates outside this whitelist. Their filesystem entry
/// points are deliberately off the DOCX/ODT import/preview path:
/// - `craft-cms`: `lutfile::list_folder` only reads directory names/metadata and
///   is not called by the Wordcraft or craft-odf readers;
/// - `craft-metadata`: `fuji::read_recipe_file` only opens a file for reading and
///   is not called by those readers; its write/create/remove calls live in an
///   inline `#[cfg(test)]` module;
/// - `craft-metafile`: ODT drawing sniffing only calls byte-based readers such as
///   `is_metafile`; the sole `std::fs::write` is in `src/tests.rs`, which is
///   included via `#[cfg(test)] mod tests` and never compiled into the app.
///
/// Assertions below pin this known surface without invoking a cargo subprocess.
const READ_PATH_DIRS: &[&str] = &[
    "vendor/wordcraft/crates/doc/src",
    "vendor/wordcraft/crates/docx/src",
    "vendor/wordcraft/crates/formats/src",
    "vendor/craft-libs/crates/docx/src",
    "vendor/craft-libs/crates/odf/src",
    "vendor/craft-libs/crates/zip/src",
    "vendor/craft-libs/crates/xml/src",
    "vendor/craft-libs/crates/wordmodel/src",
    "vendor/craft-libs/crates/flow/src",
    "vendor/craft-libs/crates/opc/src",
    "vendor/craft-libs/crates/offcrypto/src",
    "vendor/craft-libs/crates/drawingml/src",
    "vendor/craft-libs/crates/math/src",
    "vendor/craft-libs/crates/color/src",
    "vendor/craft-libs/crates/color-transform/src",
];

const FORBIDDEN_CALLS: &[&str] = &[
    "std::fs",
    "std::process",
    "std::net",
    "Command::",
    "TcpStream",
    "tempfile",
    "OpenOptions",
    "File::create",
    "write_new_file",
];

fn read_sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read source directory")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            read_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !path.to_string_lossy().contains("/tests/")
        {
            let text = fs::read_to_string(&path).expect("read source");
            out.push((path, text));
        }
    }
}

#[test]
fn writer_crate_has_no_fs_ui_localization_or_write_api() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    read_sources(&root.join("src"), &mut sources);
    assert!(!sources.is_empty());
    for (path, text) in &sources {
        for token in FORBIDDEN_CALLS {
            assert!(!text.contains(token), "{} contains {token}", path.display());
        }
        for token in [
            "wordcraft_docx::write",
            "odt::export",
            "decrypt(",
            "read_with_password(",
        ] {
            assert!(!text.contains(token), "{} calls {token}", path.display());
        }
    }
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("read manifest");
    for forbidden in [
        "nekooffice-localization",
        "nekooffice-storage",
        "nekooffice-note",
        "nsh-",
        "tauri",
        "references/",
        "wordcraft-docx = { git",
    ] {
        assert!(
            !manifest.contains(forbidden),
            "manifest contains {forbidden}"
        );
    }
    assert!(manifest.contains("../../vendor/wordcraft/crates/docx"));
    assert!(manifest.contains("../../vendor/wordcraft/crates/formats"));
    assert!(manifest.contains("../../vendor/craft-libs/crates/zip"));
    assert!(!manifest.contains("wordcraft_docx::write"));
    let zip_preflight =
        fs::read_to_string(root.join("src/zip_preflight.rs")).expect("read zip preflight source");
    for token in ["is_encrypted", "decrypt", "encrypt", "password", "manifest"] {
        assert!(
            !zip_preflight.contains(token),
            "zip_preflight must not read or print encryption metadata: {token}"
        );
    }
}

#[test]
fn vendored_read_paths_have_no_write_process_or_network_apis() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = Vec::new();
    for dir in READ_PATH_DIRS {
        read_sources(&root.join(dir), &mut sources);
    }
    assert!(sources.len() > 50, "expected vendored sources");
    for (path, text) in &sources {
        for token in FORBIDDEN_CALLS {
            assert!(!text.contains(token), "{} contains {token}", path.display());
        }
    }
}

#[test]
fn unscanned_closure_crates_keep_known_fs_surface_off_the_read_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = Vec::new();
    for dir in READ_PATH_DIRS {
        read_sources(&root.join(dir), &mut sources);
    }
    for (path, text) in &sources {
        for token in ["list_folder", "read_recipe_file", "std::fs::write"] {
            assert!(
                !text.contains(token),
                "{} calls off-path helper {token}",
                path.display()
            );
        }
    }

    let cms = fs::read_to_string(root.join("vendor/craft-libs/crates/cms/src/lutfile.rs"))
        .expect("read craft-cms lutfile source");
    assert!(cms.contains("pub fn list_folder"));
    assert!(cms.contains("std::fs::read_dir"));
    assert!(cms.contains("std::fs::metadata"));
    assert!(!cms.contains("std::fs::write"));
    assert!(!cms.contains("File::create"));

    let metadata = fs::read_to_string(root.join("vendor/craft-libs/crates/metadata/src/fuji.rs"))
        .expect("read craft-metadata fuji source");
    let production = metadata
        .split("#[cfg(test)]")
        .next()
        .expect("production prefix");
    assert!(production.contains("pub fn read_recipe_file"));
    assert!(production.contains("File::open("));
    assert!(!production.contains("std::fs::write"));
    assert!(!production.contains("File::create"));
    assert!(!production.contains("std::fs::read_dir"));
    assert!(metadata[production.len()..].contains("std::fs::write"));

    let metafile_tests =
        fs::read_to_string(root.join("vendor/craft-libs/crates/metafile/src/tests.rs"))
            .expect("read craft-metafile tests source");
    assert!(metafile_tests.contains("std::fs::write"));
    let metafile_lib =
        fs::read_to_string(root.join("vendor/craft-libs/crates/metafile/src/lib.rs"))
            .expect("read craft-metafile lib source");
    assert!(metafile_lib.contains("#[cfg(test)]\nmod tests;"));
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = craft_zip::Writer::new();
    for (name, data) in entries {
        let compression = if *name == "mimetype" {
            craft_zip::Compression::Stored
        } else {
            craft_zip::Compression::Deflated
        };
        writer.add(name, data, compression).expect("add fixture");
    }
    writer.finish().expect("finish fixture")
}

fn dir_names(path: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(path)
        .expect("read snapshot directory")
        .map(|entry| {
            entry
                .expect("snapshot entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn macros_external_relationships_altchunk_and_embedded_media_do_not_execute_or_write() {
    let root_rels = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let document = br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><w:t>Visible macro document</w:t></w:r></w:p><w:p><w:hyperlink r:id="rIdExt"><w:r><w:t>Link</w:t></w:r></w:hyperlink></w:p><w:altChunk r:id="rIdChunk"/></w:body></w:document>"#;
    let doc_rels = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdExt" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/never-fetch" TargetMode="External"/><Relationship Id="rIdChunk" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk" Target="afchunk.docx"/></Relationships>"#;
    let docx = zip(&[
        ("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.document.macroEnabled.main+xml"/></Types>"#),
        ("_rels/.rels", root_rels),
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/vbaProject.bin", b"FAKE_VBA_PROJECT"),
        ("word/afchunk.docx", b"FAKE_ALT_CHUNK"),
        ("word/media/image1.png", &[0x89, b'P', b'N', b'G']),
        ("word/activeX/activeX1.bin", b"FAKE_ACTIVEX"),
    ]);
    let odt_content = br#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3"><office:body><office:text><text:p>Visible ODT macro <text:a xlink:href="https://example.invalid/never-fetch">Link</text:a></text:p></office:text></office:body></office:document-content>"#;
    let odt = zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", odt_content),
        ("Basic/Standard/Module1.xml", b"FAKE_ODT_MACRO"),
        ("Pictures/image1.png", &[0x89, b'P', b'N', b'G']),
    ]);
    let cwd = std::env::current_dir().expect("cwd");
    let target_tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let cwd_before = dir_names(&cwd);
    let tmp_before = dir_names(&target_tmp);
    let docx_preview = WordcraftCodec.preview(DocFileFormat::Docx, &docx, 1000);
    let odt_preview = WordcraftCodec.preview(DocFileFormat::Odt, &odt, 1000);
    for result in [docx_preview, odt_preview] {
        match result {
            Ok(preview) => {
                assert!(!preview.text.contains("https://example.invalid"));
                assert!(!preview.text.contains("FAKE_"));
            }
            Err(error) => assert!(matches!(
                error,
                WriterCodecError::TooLarge
                    | WriterCodecError::InvalidDocument
                    | WriterCodecError::PasswordProtected
                    | WriterCodecError::Unsupported
                    | WriterCodecError::Unavailable
            )),
        }
    }
    assert_eq!(cwd_before, dir_names(&cwd));
    assert_eq!(tmp_before, dir_names(&target_tmp));
}
