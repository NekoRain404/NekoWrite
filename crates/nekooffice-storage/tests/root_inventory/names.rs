use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_storage::root_inventory::{
    ROOT_INVENTORY_MAX_ENTRIES, ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES,
    ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES, RootInventoryEntry, RootInventoryEntryError,
    RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing, RootInventoryName,
    RootInventoryNameError, RootInventoryPort, RootInventoryRequest, escape_inventory_display,
};
use nekooffice_storage::root_probe::CandidateRoot;

fn os(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

fn name(bytes: &[u8]) -> RootInventoryName {
    RootInventoryName::new(os(bytes)).expect("valid test name")
}

fn candidate(bytes: &[u8]) -> CandidateRoot {
    CandidateRoot::new(os(bytes)).expect("valid test candidate")
}

#[test]
fn constants_freeze_the_bounded_listing_limits() {
    assert_eq!(ROOT_INVENTORY_MAX_ENTRIES, 32);
    assert_eq!(ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES, 4096);
    assert_eq!(ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES, 255);
}

#[test]
fn request_holds_validated_candidate_root_and_hides_raw_in_debug() {
    let raw_path = b"/tmp/secret-fixture-\xFF\xFE";
    let request = RootInventoryRequest::new(candidate(raw_path));
    assert_eq!(request.root().as_os_str().as_bytes(), raw_path);
    let debug = format!("{request:?}");
    assert!(debug.starts_with("RootInventoryRequest("));
    assert!(!debug.contains("secret"));
    assert!(!debug.contains('\u{FFFD}'));
    assert_eq!(
        request.root_escaped_display(),
        "/tmp/secret-fixture-\\xFF\\xFE"
    );

    let control = RootInventoryRequest::new(candidate(b"/tmp/a\nb"));
    assert_eq!(control.root_escaped_display(), "/tmp/a\\x0Ab");
    assert_eq!(
        control.root_escaped_display(),
        escape_inventory_display(control.root().as_os_str())
    );
}

#[test]
fn name_validation_accepts_raw_bytes_and_rejects_unsafe_names() {
    assert_eq!(name(b"a").as_os_str().as_bytes(), b"a");
    assert_eq!(name("中文".as_bytes()).byte_len(), 6);
    assert_eq!(name(&[b'a'; 255]).byte_len(), 255);
    assert_eq!(name(b"line\nbreak").byte_len(), 10);
    let non_utf8 = os(b"bad-\xFF");
    let valid = RootInventoryName::new(non_utf8.clone()).expect("raw bytes allowed");
    assert_eq!(valid.as_os_str().as_bytes(), non_utf8.as_bytes());

    assert_eq!(
        RootInventoryName::new(os(b"")),
        Err(RootInventoryNameError::Empty)
    );
    assert_eq!(
        RootInventoryName::new(os(b"a\0b")),
        Err(RootInventoryNameError::NulByte)
    );
    for slash in [b"a/b".as_slice(), b"/a", b"a/"] {
        assert_eq!(
            RootInventoryName::new(os(slash)),
            Err(RootInventoryNameError::Separator),
            "{slash:?}"
        );
    }
    assert_eq!(
        RootInventoryName::new(os(b".")),
        Err(RootInventoryNameError::CurrentDirectory)
    );
    assert_eq!(
        RootInventoryName::new(os(b"..")),
        Err(RootInventoryNameError::ParentDirectory)
    );
    assert_eq!(
        RootInventoryName::new(os(&[b'a'; 256])),
        Err(RootInventoryNameError::EntryNameTooLong)
    );
}

#[test]
fn name_debug_only_reports_length_and_display_is_escaped() {
    let secret = name(b"secret-sentinel");
    let debug = format!("{secret:?}");
    assert_eq!(debug, "RootInventoryName(15)");
    assert!(!debug.contains("secret"));

    let raw_name = name(b"evil-\xFF-\x1B-tail");
    let debug = format!("{raw_name:?}");
    assert!(!debug.contains("evil"));
    assert!(!debug.contains('\u{FFFD}'));
    assert_eq!(raw_name.escaped_display(), "evil-\\xFF-\\x1B-tail");
    assert_eq!(
        raw_name.escaped_display(),
        escape_inventory_display(raw_name.as_os_str())
    );
}

#[test]
fn entry_requires_size_only_for_regular_files() {
    let kinds = [
        RootInventoryEntryKind::Directory,
        RootInventoryEntryKind::RegularFile,
        RootInventoryEntryKind::Symlink,
        RootInventoryEntryKind::Fifo,
        RootInventoryEntryKind::Socket,
        RootInventoryEntryKind::BlockDevice,
        RootInventoryEntryKind::CharacterDevice,
        RootInventoryEntryKind::Unknown,
    ];
    for kind in kinds {
        let sized = RootInventoryEntry::new(name(b"entry"), kind, Some(4));
        let without_size = RootInventoryEntry::new(name(b"entry"), kind, None);
        if kind == RootInventoryEntryKind::RegularFile {
            assert_eq!(sized.expect("regular file with size").size_bytes(), Some(4));
            assert_eq!(
                without_size.expect_err("regular file requires size"),
                RootInventoryEntryError::RegularFileSizeMissing
            );
        } else {
            assert_eq!(
                sized.expect_err("non-regular rejects size"),
                RootInventoryEntryError::NonRegularFileSizePresent
            );
            assert_eq!(without_size.expect("non-regular without size").kind(), kind);
        }
    }
    let entry = RootInventoryEntry::new(
        name(b"secret-entry"),
        RootInventoryEntryKind::RegularFile,
        Some(7),
    )
    .expect("valid regular entry");
    assert_eq!(entry.name().as_os_str().as_bytes(), b"secret-entry");
    assert_eq!(entry.kind(), RootInventoryEntryKind::RegularFile);
    assert_eq!(entry.size_bytes(), Some(7));
    let debug = format!("{entry:?}");
    assert!(!debug.contains("secret-entry"));
}

struct FailingPort;
impl RootInventoryPort for FailingPort {
    fn list_top_level(
        &self,
        _request: &RootInventoryRequest,
    ) -> Result<RootInventoryListing, RootInventoryFailure> {
        Err(RootInventoryFailure::PermissionDenied)
    }
}

fn assert_send_sync<T: Send + Sync + ?Sized>() {}

#[test]
fn failure_is_finite_and_port_is_usable_by_reference() {
    let failures = [
        RootInventoryFailure::RootMissing,
        RootInventoryFailure::RootNotDirectory,
        RootInventoryFailure::UnsafePath,
        RootInventoryFailure::PermissionDenied,
        RootInventoryFailure::Unsupported,
        RootInventoryFailure::Unavailable,
    ];
    for (index, failure) in failures.iter().enumerate() {
        assert!(!failure.to_string().is_empty());
        assert_eq!(failure, &failures[index]);
    }
    assert_ne!(
        RootInventoryFailure::RootMissing,
        RootInventoryFailure::RootNotDirectory
    );
    assert_send_sync::<dyn RootInventoryPort>();
    let request = RootInventoryRequest::new(candidate(b"/tmp/legacy"));
    let result = FailingPort.list_top_level(&request);
    assert_eq!(result, Err(RootInventoryFailure::PermissionDenied));
}
