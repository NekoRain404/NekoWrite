//! The two export destinations that cross the IPC boundary: the vault write the
//! PDF Save button uses, and the CUPS print command's argument/error contract.
//!
//! These drive the same public helpers the `#[tauri::command]` wrappers call,
//! not a re-implementation of them: the wrapper's only extra job is
//! `require_opened_vault`, which `vault_auth_test.rs` already exercises for the
//! command layer.

use std::path::{Path, PathBuf};

use nekowite_lib::commands::fs::{
    decode_export_payload, write_export_file_bytes, MAX_EXPORT_BYTES,
};
use nekowite_lib::commands::print::{lp_arguments, parse_job_id, unsupported_platform_error};

fn temp_vault(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nekowite-export-print-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn writes_binary_bytes_through_the_atomic_publish() {
    let vault = temp_vault("write");
    // [0, 1, 2, 3] — bytes that are not valid UTF-8 are the point: this is the
    // binary path, not `write_file`.
    let written =
        write_export_file_bytes(vault.to_str().unwrap(), "out/nested/export.pdf", "AAECAw==")
            .expect("a fresh path inside the vault is writable");
    assert_eq!(std::fs::read(&written).unwrap(), vec![0, 1, 2, 3]);
    assert!(Path::new(&written).starts_with(&vault));
    // The staged sibling must not survive a successful publish.
    let leftovers: Vec<_> = std::fs::read_dir(vault.join("out/nested"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary files left behind: {leftovers:?}"
    );
    let _ = std::fs::remove_dir_all(&vault);
}

#[test]
fn refuses_a_destination_outside_the_vault() {
    let vault = temp_vault("escape");
    let outside = vault
        .parent()
        .unwrap()
        .join(format!("nekowite-escape-{}.pdf", std::process::id()));
    let _ = std::fs::remove_file(&outside);
    let error = write_export_file_bytes(vault.to_str().unwrap(), "../escape.pdf", "AAECAw==")
        .expect_err("a parent-directory path must be refused");
    assert!(
        error.contains("path escapes vault"),
        "unexpected error: {error}"
    );
    assert!(
        !outside.exists(),
        "nothing may be written outside the vault"
    );
    let _ = std::fs::remove_dir_all(&vault);
}

#[test]
fn rejects_invalid_base64_before_touching_the_disk() {
    let vault = temp_vault("base64");
    let error = write_export_file_bytes(vault.to_str().unwrap(), "bad.pdf", "not base64!!")
        .expect_err("invalid base64 is refused");
    assert!(error.contains("base64"), "unexpected error: {error}");
    assert!(!vault.join("bad.pdf").exists());
    let _ = std::fs::remove_dir_all(&vault);
}

#[test]
fn the_size_limit_is_checked_before_decoding() {
    // Four decoded bytes against a three-byte cap; the encoded-length guard
    // rejects it first, which is the point — the oversized string is never
    // decoded into an allocation.
    let error = decode_export_payload("AAAAAA==", 3).expect_err("over the cap");
    assert!(error.contains("limit"), "unexpected error: {error}");
    assert_eq!(decode_export_payload("AAAA", 3).unwrap(), vec![0, 0, 0]);
    assert_eq!(MAX_EXPORT_BYTES, 200 * 1024 * 1024);
}

#[test]
fn print_arguments_keep_a_path_with_spaces_as_one_word() {
    let args = lp_arguments(Path::new("/tmp/a note with spaces.pdf"));
    assert_eq!(args.len(), 1);
    assert_eq!(args[0], "/tmp/a note with spaces.pdf");
}

#[test]
fn print_job_id_is_read_from_lp_output() {
    assert_eq!(
        parse_job_id("request id is Office-42 (1 file(s))"),
        Some("Office-42".to_string())
    );
    assert_eq!(parse_job_id("nothing useful"), None);
}

#[test]
fn the_non_linux_refusal_is_actionable() {
    let message = unsupported_platform_error("windows");
    assert!(message.contains("only implemented on Linux"));
    assert!(message.contains("Save PDF"));
}
