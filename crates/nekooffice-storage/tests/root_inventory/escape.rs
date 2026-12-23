use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use nekooffice_storage::root_inventory::escape_inventory_display;
use nekooffice_storage::root_probe::CandidateRoot;

fn escape_bytes(bytes: &[u8]) -> String {
    escape_inventory_display(&OsString::from_vec(bytes.to_vec()))
}

fn escape_str(text: &str) -> String {
    escape_inventory_display(std::ffi::OsStr::new(text))
}

#[test]
fn printable_characters_and_slashes_stay_as_is() {
    assert_eq!(escape_str("plain/file.txt"), "plain/file.txt");
    assert_eq!(escape_str("中文🙂"), "中文🙂");
    assert_eq!(escape_bytes(b"ascii space"), "ascii space");
}

#[test]
fn backslash_is_doubled() {
    assert_eq!(escape_str("a\\b"), "a\\\\b");
    assert_eq!(escape_bytes(b"\\"), "\\\\");
}

#[test]
fn c0_and_del_use_uppercase_hex_byte_escapes() {
    assert_eq!(escape_str("\0"), "\\x00");
    assert_eq!(escape_str("\n"), "\\x0A");
    assert_eq!(escape_str("\u{001F}"), "\\x1F");
    assert_eq!(escape_str("\u{007F}"), "\\x7F");
    for code in 0u32..=0x1F {
        let text = char::from_u32(code).expect("valid C0");
        assert_eq!(escape_str(&text.to_string()), format!("\\x{code:02X}"));
    }
}

#[test]
fn c1_uses_unicode_escape_distinct_from_invalid_raw_bytes() {
    assert_eq!(escape_str("\u{0080}"), "\\u{0080}");
    assert_eq!(escape_str("\u{009F}"), "\\u{009F}");
    assert_eq!(escape_bytes(b"\x80"), "\\x80");
    assert_eq!(escape_bytes(b"\x9F"), "\\x9F");
    assert_ne!(escape_str("\u{0080}"), escape_bytes(b"\x80"));
}

#[test]
fn listed_bidi_controls_use_uppercase_unicode_escapes() {
    let controls = [
        0x061Cu32, 0x200E, 0x200F, 0x202A, 0x202B, 0x202C, 0x202D, 0x202E, 0x2066, 0x2067, 0x2068,
        0x2069,
    ];
    for code in controls {
        let text = char::from_u32(code).expect("valid bidi");
        assert_eq!(escape_str(&text.to_string()), format!("\\u{{{code:04X}}}"));
    }
    // Neighbouring characters outside the frozen list stay untouched.
    for code in [0x061Du32, 0x200D, 0x202F, 0x206A] {
        let text = char::from_u32(code).expect("valid neighbour");
        assert_eq!(escape_str(&text.to_string()), text.to_string());
    }
}

#[test]
fn invalid_utf8_bytes_escape_individually_with_uppercase_hex() {
    assert_eq!(escape_bytes(b"\xFF"), "\\xFF");
    assert_eq!(escape_bytes(b"\xAB"), "\\xAB");
    assert_eq!(escape_bytes(b"a\xFFb"), "a\\xFFb");
    assert_eq!(escape_bytes(b"\x80"), "\\x80");
    // Truncated multi-byte sequence at the end escapes each byte.
    assert_eq!(escape_bytes(b"\xE2\x82"), "\\xE2\\x82");
    // Invalid continuation is reported per offending byte.
    assert_eq!(escape_bytes(b"\xC3("), "\\xC3(");
    assert_eq!(escape_bytes(b"\xE2\x28\xA1"), "\\xE2(\\xA1");
}

#[test]
fn mixed_valid_invalid_control_and_bidi_render_together() {
    let mut bytes = b"ok-".to_vec();
    bytes.push(0xFF);
    bytes.extend_from_slice(b"/\n");
    bytes.extend_from_slice("\u{200E}".as_bytes());
    bytes.push(0x1B);
    assert_eq!(escape_bytes(&bytes), "ok-\\xFF/\\x0A\\u{200E}\\x1B");
    // 0x9B as raw invalid byte collides neither with the C1 U+009B escape.
    assert_eq!(escape_bytes(b"\x9B"), "\\x9B");
    assert_eq!(escape_str("\u{009B}"), "\\u{009B}");
}

#[test]
fn new_escaper_extends_but_does_not_change_candidate_root_escaped_display() {
    let raw = b"/tmp/\xFF";
    let root = CandidateRoot::new(OsString::from_vec(raw.to_vec())).expect("valid root");
    assert_eq!(root.escaped_display(), "/tmp/\\xFF");
    assert_eq!(escape_inventory_display(root.as_os_str()), "/tmp/\\xFF");
    // The legacy CandidateRoot escaper is intentionally left untouched; the
    // new escaper additionally escapes control characters.
    let control =
        CandidateRoot::new(OsString::from_vec(b"/tmp/a\nb".to_vec())).expect("valid control root");
    assert_eq!(control.escaped_display(), "/tmp/a\nb");
    assert_eq!(
        escape_inventory_display(control.as_os_str()),
        "/tmp/a\\x0Ab"
    );
}
