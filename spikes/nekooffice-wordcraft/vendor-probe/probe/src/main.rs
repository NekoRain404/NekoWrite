//! NKO-401-W0 vendored-dependency feasibility probe.
//! Read-only codec surface only: DOCX/ODT import -> plain text, and DOCX encryption detection.

use std::fs;
use std::path::PathBuf;

use wordcraft_doc::StoryRef;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures")
        .join(name);
    fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn preview(s: &str, n: usize) -> String {
    s.chars().take(n).collect::<String>().replace('\n', "\\n")
}

fn main() {
    let docx = fixture("tdf108806.docx");
    assert!(!wordcraft_docx::is_encrypted(&docx), "plain DOCX must not be encrypted");
    let doc = wordcraft_docx::read(&docx).expect("DOCX import");
    let text = doc.plain_text(StoryRef::Body);
    assert!(text.contains("First part of a line (before CRLF)"));
    println!(
        "docx: bytes={} is_encrypted={} text_chars={} preview={:?}",
        docx.len(),
        wordcraft_docx::is_encrypted(&docx),
        text.chars().count(),
        preview(&text, 60)
    );

    let encrypted = wordcraft_docx::encrypt(&docx, "nko-probe").expect("encrypt DOCX");
    assert!(wordcraft_docx::is_encrypted(&encrypted), "encrypted DOCX must be detected");
    let decrypted = wordcraft_docx::read_with_password(&encrypted, Some("nko-probe"))
        .expect("decrypt with correct password");
    assert_eq!(decrypted.plain_text(StoryRef::Body), text);
    assert!(
        wordcraft_docx::read_with_password(&encrypted, Some("wrong-password")).is_err(),
        "wrong password must be an error"
    );
    println!(
        "encrypted-docx: bytes={} is_encrypted={} decrypt_ok=true wrong_password_error=true",
        encrypted.len(),
        wordcraft_docx::is_encrypted(&encrypted)
    );

    let odt = fixture("space.odt");
    assert!(!wordcraft_docx::is_encrypted(&odt));
    let odoc = wordcraft_formats::import("odt", &odt)
        .expect("odt handler")
        .expect("ODT import");
    let otext = odoc.plain_text(StoryRef::Body);
    assert!(otext.contains("According the ODF 1.2 specification"));
    println!(
        "odt: bytes={} is_encrypted_by_docx_probe={} text_chars={} preview={:?}",
        odt.len(),
        wordcraft_docx::is_encrypted(&odt),
        otext.chars().count(),
        preview(&otext, 60)
    );

    assert!(wordcraft_docx::read(&[0u8; 32]).is_err());
    assert!(wordcraft_formats::import("odt", &[0u8; 32]).expect("odt handler").is_err());
    println!("malformed: rejected without panic");
    println!("vendor codec probe passed");
}
