//! Deterministic DOCX/ODT bytes, temp roots, ports and session helpers.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, LocalePreference};
use nekooffice_platform::SelectedFilePort;
use nekooffice_writer::{WordcraftCodec, WriterCodecPort};
use nsh_core::picker::PickedFile;
use nsh_core::prelude::*;

use crate::note::{NoteFilePorts, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

pub(crate) fn locale_snapshot(tag: &str) -> LocaleSnapshot {
    let resolved = builtin_catalogs()
        .expect("builtin catalogs")
        .resolve(&LanguageTag::parse(tag).expect("locale tag"))
        .expect("resolve locale");
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        LocalePreference::System,
        resolved,
    )
}

pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn new(label: &str) -> Result<Self, String> {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target")
            })
            .join("nko-writer-tests");
        std::fs::create_dir_all(&base).map_err(|error| error.to_string())?;
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| error.to_string())?;
        let path = base.join(format!(
            "{label}-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).map_err(|error| error.to_string())?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| error.to_string())?;
        Ok(Self { path })
    }

    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn ports(selected: Arc<dyn SelectedFilePort>, codec: Arc<dyn WriterCodecPort>) -> NoteFilePorts {
    NoteFilePorts::new(
        selected,
        crate::startup_migration::unavailable_existing_file_port(),
        crate::startup_migration::unavailable_selected_file_read_port(),
    )
    .with_writer_codec_port(codec)
}

pub(crate) fn ports_with_codec(codec: Arc<dyn WriterCodecPort>) -> NoteFilePorts {
    ports(
        crate::startup_migration::unavailable_selected_file_port(),
        codec,
    )
}

pub(crate) fn ports_with_selected(
    selected: Arc<dyn SelectedFilePort>,
    codec: Arc<dyn WriterCodecPort>,
) -> NoteFilePorts {
    ports(selected, codec)
}

pub(crate) fn default_ports() -> NoteFilePorts {
    ports(
        crate::startup_migration::unavailable_selected_file_port(),
        Arc::new(WordcraftCodec),
    )
}

pub(crate) fn make_note(ports: NoteFilePorts, ticket_seed: u64) -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        ticket_seed,
        signal(false),
        ports,
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

pub(crate) fn make_note_locale(ports: NoteFilePorts, tag: &str) -> NoteUi {
    make_note(ports, 0).with_locale_snapshot(signal(locale_snapshot(tag)))
}

pub(crate) fn picked(name: &str, bytes: &[u8]) -> PickedFile {
    PickedFile::new(
        name,
        "application/octet-stream",
        nsh_core::ImageData::new(bytes.to_vec()),
    )
}

pub(crate) fn picked_too_large(name: &str, len: u64) -> PickedFile {
    PickedFile::too_large(name, "application/octet-stream", len)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn record(out: &mut Vec<u8>, name: &[u8], data: &[u8]) {
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
}

fn u16s(out: &mut Vec<u8>, values: &[u16]) {
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

fn u32s(out: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

pub(crate) fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let (name, offset) = (name.as_bytes(), out.len() as u32);
        out.extend_from_slice(b"PK\x03\x04");
        u16s(&mut out, &[20, 0x0800, 0, 0, 0]);
        record(&mut out, name, data);
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        central.extend_from_slice(b"PK\x01\x02");
        u16s(&mut central, &[20, 20, 0x0800, 0, 0, 0]);
        record(&mut central, name, data);
        u16s(&mut central, &[0, 0, 0]);
        u32s(&mut central, &[0, offset]);
        central.extend_from_slice(name);
    }
    let (central_offset, central_size) = (out.len() as u32, central.len() as u32);
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    u16s(
        &mut out,
        &[0, 0, entries.len() as u16, entries.len() as u16],
    );
    u32s(&mut out, &[central_size, central_offset]);
    u16s(&mut out, &[0]);
    out
}

pub(crate) fn docx_bytes(body: &str) -> Vec<u8> {
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    stored_zip(&[
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
    ])
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(crate) fn docx_with_text(value: &str) -> Vec<u8> {
    docx_bytes(&format!(
        "<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
        xml_escape(value)
    ))
}

pub(crate) fn odt_bytes(content: &str) -> Vec<u8> {
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text>{content}</office:text></office:body></office:document-content>"#
    );
    stored_zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", root.as_bytes()),
    ])
}

pub(crate) fn odt_with_text(value: &str) -> Vec<u8> {
    odt_bytes(&format!("<text:p>{}</text:p>", xml_escape(value)))
}
