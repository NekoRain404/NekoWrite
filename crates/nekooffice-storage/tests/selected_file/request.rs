use nekooffice_storage::selected_file::{
    MAX_SELECTED_FILE_BYTES, SelectedFileTarget, SelectedFileWriteRequest,
    SelectedFileWriteRequestError as E,
};

fn target() -> SelectedFileTarget {
    SelectedFileTarget::new("/fixture/root/note.md").expect("valid target")
}

#[test]
fn request_accepts_empty_bytes_and_enforces_nonzero_attempt() {
    let request = SelectedFileWriteRequest::new(target(), Vec::new(), 7).expect("valid request");
    assert_eq!(request.target(), &target());
    assert!(request.bytes().is_empty());
    assert_eq!(request.attempt(), 7);
    assert_eq!(request.clone(), request);

    assert_eq!(
        SelectedFileWriteRequest::new(target(), b"bytes".to_vec(), 0).err(),
        Some(E::ZeroAttempt)
    );
    let max_attempt =
        SelectedFileWriteRequest::new(target(), b"x".to_vec(), u64::MAX).expect("nonzero attempt");
    assert_eq!(max_attempt.attempt(), u64::MAX);
}

#[test]
fn request_enforces_the_exact_8_mib_bytes_bound() {
    let at_limit = vec![b'a'; MAX_SELECTED_FILE_BYTES];
    let request = SelectedFileWriteRequest::new(target(), at_limit.clone(), 1)
        .expect("exactly 8 MiB accepted");
    assert_eq!(request.bytes().len(), 8_388_608);
    assert_eq!(request.bytes(), at_limit.as_slice());

    let over = vec![b'a'; MAX_SELECTED_FILE_BYTES + 1];
    assert_eq!(
        SelectedFileWriteRequest::new(target(), over, 1).err(),
        Some(E::BytesTooLong)
    );
}

#[test]
fn request_debug_and_errors_never_expose_target_or_bytes() {
    let target =
        SelectedFileTarget::new("/fixture/private-sentinel/note.md").expect("valid target");
    let request = SelectedFileWriteRequest::new(target, b"private-sentinel-bytes".to_vec(), 42)
        .expect("valid request");
    let debug = format!("{request:?}");
    assert!(debug.contains("attempt=42"));
    assert!(debug.contains("bytes_len=22"));
    assert!(debug.contains("target_len="));
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("note.md"));
    assert!(!debug.contains("private-sentinel-bytes"));
    for error in [E::ZeroAttempt, E::BytesTooLong] {
        let text = format!("{error:?} {error}");
        assert!(!text.contains("private-sentinel"));
        assert_eq!(format!("{error:?}"), format!("{error}"));
    }
}
