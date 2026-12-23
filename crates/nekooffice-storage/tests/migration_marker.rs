use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;

use nekooffice_storage::fresh_root::FreshRootRequest;
use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerFileBytes, MarkerFileBytesError,
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MarkerSlotRequestError,
};
use nekooffice_storage::{
    AttemptId, Candidate, CommitPort, InspectOutcome, PublishGuard, PublishOutcome,
    ReadBackOutcome, StageOutcome, Staged, SyncOutcome,
};

fn os_bytes(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

fn fresh_root_accepts_base(base: &OsString) -> bool {
    FreshRootRequest::new(
        base.clone(),
        "nekooffice",
        "dev.nekowite.app",
        "nekooffice.migration",
        b"record".to_vec(),
    )
    .is_ok()
}

#[test]
fn migration_marker_constants_match_the_frozen_marker_protocol_values() {
    assert_eq!(MIGRATION_MARKER_LEAF, "nekooffice.migration");
    assert_eq!(MIGRATION_MARKER_MAX_FILE_BYTES, 8344);
}

#[test]
fn migration_marker_request_accepts_root_and_absolute_bases_and_hides_raw_debug() {
    for base in ["/", "/nekooffice", "/a/b", "/fixture-root/nko129"] {
        let request = MarkerSlotRequest::new(base).expect("valid base");
        assert_eq!(request.base(), OsStr::new(base));
    }
    let non_utf8 = os_bytes(b"/fixture-root/secret-\xFF");
    let request = MarkerSlotRequest::new(non_utf8.clone()).expect("raw bytes preserved");
    assert_eq!(request.base(), non_utf8.as_os_str());
    let sentinel = MarkerSlotRequest::new("/private-sentinel-base").expect("valid");
    let debug = format!("{sentinel:?}");
    assert!(debug.contains("base_len="));
    assert!(!debug.contains("private-sentinel"));
}

#[test]
fn migration_marker_request_matches_fresh_root_base_rules_and_rejects_unsafe_shapes() {
    let cases: &[(&[u8], Option<MarkerSlotRequestError>)] = &[
        (b"/", None),
        (b"/nekooffice", None),
        (b"/a/b", None),
        (b"/secret-\xFF", None),
        (b"", Some(MarkerSlotRequestError::Empty)),
        (b"relative", Some(MarkerSlotRequestError::Relative)),
        (b"a/b", Some(MarkerSlotRequestError::Relative)),
        (b"/a\0b", Some(MarkerSlotRequestError::NulByte)),
        (b"/.", Some(MarkerSlotRequestError::CurrentDirectory)),
        (b"/..", Some(MarkerSlotRequestError::ParentDirectory)),
        (b"/a/.", Some(MarkerSlotRequestError::CurrentDirectory)),
        (b"/a/..", Some(MarkerSlotRequestError::ParentDirectory)),
        (b"/a/", Some(MarkerSlotRequestError::EmptySegment)),
        (b"//", Some(MarkerSlotRequestError::EmptySegment)),
        (b"///", Some(MarkerSlotRequestError::EmptySegment)),
        (b"/a//b", Some(MarkerSlotRequestError::EmptySegment)),
        (b"/a/b/", Some(MarkerSlotRequestError::EmptySegment)),
    ];
    for (bytes, expected) in cases {
        let base = os_bytes(bytes);
        let marker = MarkerSlotRequest::new(base.clone());
        assert_eq!(
            marker.as_ref().err().copied(),
            *expected,
            "marker base {:?}",
            String::from_utf8_lossy(bytes)
        );
        assert_eq!(
            marker.is_ok(),
            fresh_root_accepts_base(&base),
            "fresh-root parity for {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
}

#[test]
fn migration_marker_file_bytes_enforces_the_8344_bound_without_leaking_content() {
    let mut sentinel = b"private-sentinel".to_vec();
    sentinel.resize(MIGRATION_MARKER_MAX_FILE_BYTES, b'x');
    let bytes = MarkerFileBytes::new(sentinel.clone()).expect("at the limit");
    assert_eq!(bytes.len(), 8344);
    assert_eq!(bytes.bytes(), sentinel.as_slice());
    assert_eq!(bytes.as_slice(), sentinel.as_slice());
    assert!(!bytes.is_empty());
    let debug = format!("{bytes:?}");
    assert!(debug.contains("len=8344"));
    assert!(!debug.contains("private-sentinel"));

    let too_long = vec![b'x'; MIGRATION_MARKER_MAX_FILE_BYTES + 1];
    let error = MarkerFileBytes::new(too_long).expect_err("over limit");
    assert_eq!(error, MarkerFileBytesError::TooLong);
    assert!(!error.to_string().contains('x'));

    let present = MarkerInspectOutcome::Present(bytes.clone());
    let outcome_debug = format!("{present:?}");
    assert!(outcome_debug.starts_with("Present("));
    assert!(!outcome_debug.contains("private-sentinel"));
    assert_eq!(format!("{:?}", MarkerInspectOutcome::Absent), "Absent");
    assert_eq!(MarkerInspectOutcome::Absent, MarkerInspectOutcome::Absent);
    assert_ne!(MarkerInspectOutcome::Absent, present);
}

#[test]
fn migration_marker_slot_failure_is_a_finite_payload_free_enumeration() {
    let all = [
        MarkerSlotFailure::BaseMissing,
        MarkerSlotFailure::BaseNotDirectory,
        MarkerSlotFailure::UnsafePath,
        MarkerSlotFailure::NotRegular,
        MarkerSlotFailure::Oversized,
        MarkerSlotFailure::PermissionDenied,
        MarkerSlotFailure::Unsupported,
        MarkerSlotFailure::Unavailable,
    ];
    let names = [
        "BaseMissing",
        "BaseNotDirectory",
        "UnsafePath",
        "NotRegular",
        "Oversized",
        "PermissionDenied",
        "Unsupported",
        "Unavailable",
    ];
    for (failure, name) in all.iter().zip(names) {
        assert_eq!(format!("{failure:?}"), name);
        assert_eq!(failure.to_string(), name);
        let copied = *failure;
        assert_eq!(copied, *failure);
    }
    assert_eq!(all.len(), 8);
}

struct NullCommit;

impl CommitPort for NullCommit {
    fn stage(&mut self, _: &AttemptId, _: &Candidate) -> StageOutcome {
        StageOutcome::Failed(nekooffice_storage::RefusalReason::PersistenceFailed)
    }
    fn inspect(&mut self, _: &AttemptId) -> InspectOutcome {
        InspectOutcome::Failed
    }
    fn publish(&mut self, _: &AttemptId, _: Staged, _: &PublishGuard) -> PublishOutcome {
        PublishOutcome::Unknown
    }
    fn sync_after_publish(&mut self, _: &AttemptId) -> SyncOutcome {
        SyncOutcome::Failed
    }
    fn read_back(&mut self, _: &AttemptId) -> ReadBackOutcome {
        ReadBackOutcome::Failed
    }
    fn discard(&mut self, _: &AttemptId, _: Staged) {}
}

struct NullPort;

impl MarkerSlotPort for NullPort {
    fn bind_commit_port(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
        assert!(request.base().as_encoded_bytes().starts_with(b"/"));
        Ok(Box::new(NullCommit))
    }

    fn inspect(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        Ok(MarkerInspectOutcome::Absent)
    }
}

#[test]
fn migration_marker_slot_port_is_send_sync_and_binds_a_send_commit_port() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    fn assert_send<T: Send + ?Sized>() {}
    assert_send_sync::<dyn MarkerSlotPort>();
    assert_send::<Box<dyn CommitPort + Send>>();

    let port: &dyn MarkerSlotPort = &NullPort;
    let request = MarkerSlotRequest::new("/fixture-root/base").expect("valid");
    let commit = port.bind_commit_port(&request).expect("bound");
    let _: Box<dyn CommitPort + Send> = commit;
    assert_eq!(port.inspect(&request), Ok(MarkerInspectOutcome::Absent));
}
