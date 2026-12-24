use super::*;

fn setup_old(
    port: &dyn SaveHistoryPort,
    root: &crate::VerifiedRoot,
    path: &std::path::Path,
) -> (HistoryCaptureRequest, nekooffice_storage::Fingerprint) {
    let epoch = HistoryRootEpoch::new(root.generation().get()).expect("epoch");
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let write = SelectedFileWriteRequest::new(target.clone(), b"old".to_vec(), 1).expect("write");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&write, &CancelFlag::new());
    let baseline = creation.created_baseline().expect("baseline").clone();
    let candidate = crate::history_content_fingerprint(b"new");
    let request = HistoryCaptureRequest {
        root_epoch: epoch,
        target,
        baseline,
        candidate_fingerprint: candidate.clone(),
        attempt: 8,
        nonce: [11u8; 16],
        captured_at_ms: 9,
    };
    let _ = port;
    (request, candidate)
}

#[test]
fn stale_epoch_and_salt_fail_closed_without_regenerating() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    assert!(matches!(
        port.capture_old_version(
            &HistoryCaptureRequest {
                root_epoch: HistoryRootEpoch::new(999).expect("epoch"),
                ..request.clone()
            },
            &CancelFlag::new(),
        ),
        HistoryCaptureOutcome::StaleRoot
    ));
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = staged;
    let salt = file
        .parent()
        .expect("base")
        .join("nekooffice/history/v1/salt");
    std::fs::remove_file(&salt).expect("remove salt");
    let list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(
        list,
        HistoryListOutcome::Failed | HistoryListOutcome::Unavailable
    ));
    assert!(!salt.exists(), "salt must not be regenerated");
    let again = port.capture_old_version(
        &HistoryCaptureRequest {
            nonce: [12u8; 16],
            attempt: 9,
            ..request
        },
        &CancelFlag::new(),
    );
    assert!(matches!(
        again,
        HistoryCaptureOutcome::Unavailable | HistoryCaptureOutcome::Failed
    ));
    assert!(!salt.exists());
}

#[test]
fn reconcile_pending_table_and_missing_target_still_lists_ordinary() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let confirmed = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged,
        },
        &CancelFlag::new(),
    );
    assert!(matches!(confirmed, HistoryConfirmOutcome::Committed { .. }));
    std::fs::remove_file(&file).expect("remove target");
    let list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    match list {
        HistoryListOutcome::Listed(entries) => {
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].state, HistoryVersionState::Ordinary);
        }
        other => panic!("list: {other:?}"),
    }
    let read = port.read_version(
        &HistoryReadRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            document_key: nekooffice_storage::save_history::HistoryDocumentKey::new("missing")
                .unwrap(),
            version_id: nekooffice_storage::save_history::HistoryVersionId::new(
                "00000000000000000001-00",
            )
            .unwrap(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(read, HistoryReadOutcome::NotFound));
}

#[test]
fn reconcile_pending_not_published_deletes_and_unresolved_protects() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = staged;
    let reconcile = port.reconcile(
        &HistoryReconcileRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert_eq!(reconcile, HistoryReconcileOutcome::Reconciled);
    let list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(list, HistoryListOutcome::Listed(entries) if entries.is_empty()));

    let staged = match port.capture_old_version(
        &HistoryCaptureRequest {
            nonce: [21u8; 16],
            attempt: 10,
            ..request.clone()
        },
        &CancelFlag::new(),
    ) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = staged;
    std::fs::write(&file, b"third").expect("external edit");
    let reconcile = port.reconcile(
        &HistoryReconcileRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert_eq!(reconcile, HistoryReconcileOutcome::Reconciled);
    let list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    match list {
        HistoryListOutcome::Listed(entries) => {
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].state, HistoryVersionState::Unreconciled);
            assert_eq!(entries[0].provenance, HistoryProvenance::CurrentDocument);
        }
        other => panic!("list: {other:?}"),
    }
}

#[test]
fn external_edit_path_reuse_still_lists_with_confirm_provenance() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged,
        },
        &CancelFlag::new(),
    );
    std::fs::write(&file, b"edited elsewhere").expect("edit");
    let target = SelectedFileTarget::new(file.as_os_str().to_os_string()).expect("target");
    let read_req = SelectedFileReadRequest::new(target.clone(), 2).expect("read req");
    let baseline =
        match LinuxSelectedFileReadPort::new().read_existing_file(&read_req, &CancelFlag::new()) {
            nekooffice_storage::selected_file_read::SelectedFileReadOutcome::Read(snapshot) => {
                snapshot.baseline().clone()
            }
            other => panic!("read baseline: {other:?}"),
        };
    let list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target,
            baseline,
        },
        &CancelFlag::new(),
    );
    match list {
        HistoryListOutcome::Listed(entries) => {
            assert_eq!(entries.len(), 1);
            assert_eq!(
                entries[0].provenance,
                HistoryProvenance::EarlierPathNeedConfirm
            );
        }
        other => panic!("list: {other:?}"),
    }
}

fn make_file_baseline(
    path: &std::path::Path,
    bytes: &[u8],
) -> nekooffice_storage::selected_file::CreatedFileBaseline {
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let write = SelectedFileWriteRequest::new(target, bytes.to_vec(), 1).expect("write");
    LinuxSelectedFilePort::new()
        .write_new_file_with_baseline(&write, &CancelFlag::new())
        .created_baseline()
        .expect("baseline")
        .clone()
}

#[test]
fn path_a_history_does_not_break_path_b_empty_list() {
    let _serial = serial();
    let (root, file_a) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file_a);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged,
        },
        &CancelFlag::new(),
    );
    let file_b = file_a.parent().unwrap().join("second.md");
    let baseline_b = make_file_baseline(&file_b, b"second");
    let target_b = SelectedFileTarget::new(file_b.as_os_str().to_os_string()).unwrap();
    let listed = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: target_b,
            baseline: baseline_b,
        },
        &CancelFlag::new(),
    );
    assert!(matches!(listed, HistoryListOutcome::Listed(entries) if entries.is_empty()));
}

#[test]
fn confirm_ignores_binding_update_failure_after_pending_becomes_ordinary() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let path_dir = file
        .parent()
        .unwrap()
        .join("nekooffice/history/v1/paths")
        .join(staged.path_key.as_str());
    std::fs::remove_dir_all(&path_dir).expect("remove path binding dir");
    std::fs::write(&path_dir, b"not a directory").expect("block path binding dir");
    let outcome = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged,
        },
        &CancelFlag::new(),
    );
    assert!(
        matches!(outcome, HistoryConfirmOutcome::Committed { .. }),
        "{outcome:?}"
    );
}

#[test]
fn record_path_or_binding_mismatch_corrupts_list_and_read() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged: staged.clone(),
        },
        &CancelFlag::new(),
    );
    let record = file.parent().unwrap().join(format!(
        "nekooffice/history/v1/docs/{}/ordinary/{}.nhv",
        staged.document_key.as_str(),
        staged.version_id.as_str()
    ));
    let text = String::from_utf8(std::fs::read(&record).expect("record")).expect("utf8");
    let split = text.find("\n---\n").expect("separator");
    let original_header = &text[..split];
    let mut fixed_header = String::new();
    for (index, line) in original_header.split('\n').enumerate() {
        if index > 0 {
            fixed_header.push('\n');
        }
        if line.starts_with("path=") {
            fixed_header
                .push_str("path=ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff");
        } else {
            fixed_header.push_str(line);
        }
    }
    let mut bytes = fixed_header.into_bytes();
    bytes.extend_from_slice(&text.as_bytes()[split..]);
    std::fs::write(&record, bytes).expect("corrupt");
    let listed = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(listed, HistoryListOutcome::Failed));
    let read = port.read_version(
        &HistoryReadRequest {
            root_epoch: request.root_epoch,
            target: request.target,
            document_key: staged.document_key,
            version_id: staged.version_id,
        },
        &CancelFlag::new(),
    );
    assert!(matches!(read, HistoryReadOutcome::IntegrityFailed));
}

#[test]
fn tmp_write_and_link_failures_leave_no_pending_and_retry_succeeds() {
    let _serial = serial();
    use std::sync::atomic::Ordering;
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    super::super::store::FAIL_TMP_WRITE.store(true, Ordering::SeqCst);
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Unavailable | HistoryCaptureOutcome::Failed
    ));
    super::super::store::FAIL_TMP_WRITE.store(false, Ordering::SeqCst);
    super::super::store::FAIL_LINK.store(true, Ordering::SeqCst);
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Unavailable | HistoryCaptureOutcome::Failed
    ));
    super::super::store::FAIL_LINK.store(false, Ordering::SeqCst);
    let pending = file.parent().unwrap().join("nekooffice/history/v1/docs");
    if pending.exists() {
        for entry in std::fs::read_dir(&pending).expect("docs") {
            let entry = entry.expect("entry");
            let pending_dir = entry.path().join("pending");
            if pending_dir.exists() {
                assert_eq!(std::fs::read_dir(&pending_dir).unwrap().count(), 0);
            }
        }
    }
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Staged(_)
    ));
}

#[test]
fn pending_written_then_restart_is_hidden_then_reconciled_away() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Staged(_)
    ));
    let restarted = root.save_history_port().expect("restarted port");
    let list = restarted.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(list, HistoryListOutcome::Listed(entries) if entries.is_empty()));
    assert_eq!(
        restarted.reconcile(
            &HistoryReconcileRequest {
                root_epoch: request.root_epoch,
                target: request.target.clone(),
                baseline: request.baseline.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryReconcileOutcome::Reconciled
    );
    let list = restarted.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target,
            baseline: request.baseline,
        },
        &CancelFlag::new(),
    );
    assert!(matches!(list, HistoryListOutcome::Listed(entries) if entries.is_empty()));
}

#[test]
fn prune_deletion_failure_preserves_extra_ordinary_entries() {
    let _serial = serial();
    use std::sync::atomic::Ordering;
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let mut latest = None;
    for index in 0..11u8 {
        let staged = match port.capture_old_version(
            &HistoryCaptureRequest {
                nonce: [index + 1; 16],
                attempt: 20 + u64::from(index),
                ..request.clone()
            },
            &CancelFlag::new(),
        ) {
            HistoryCaptureOutcome::Staged(staged) => staged,
            other => panic!("capture {index}: {other:?}"),
        };
        if index == 10 {
            super::super::reconcile::FAIL_PRUNE.store(true, Ordering::SeqCst);
        }
        latest = Some(port.confirm_published(
            &HistoryConfirmRequest {
                root_epoch: request.root_epoch,
                staged,
            },
            &CancelFlag::new(),
        ));
    }
    super::super::reconcile::FAIL_PRUNE.store(false, Ordering::SeqCst);
    assert!(matches!(
        latest,
        Some(HistoryConfirmOutcome::CommittedPruneDeferred)
    ));
    let listed = match port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target,
            baseline: request.baseline,
        },
        &CancelFlag::new(),
    ) {
        HistoryListOutcome::Listed(entries) => entries,
        other => panic!("list: {other:?}"),
    };
    assert_eq!(listed.len(), 11);
}

#[test]
fn fsync_failure_leaves_no_pending_and_retry_succeeds() {
    use std::sync::atomic::Ordering;
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    super::super::store::FAIL_FSYNC.store(true, Ordering::SeqCst);
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Unavailable | HistoryCaptureOutcome::Failed
    ));
    super::super::store::FAIL_FSYNC.store(false, Ordering::SeqCst);
    assert!(matches!(
        port.capture_old_version(&request, &CancelFlag::new()),
        HistoryCaptureOutcome::Staged(_)
    ));
}

#[test]
fn stale_root_matrix_retains_pending_and_confirmed_state_without_unsafe_mutation() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let root_path = file.parent().unwrap().join("nekooffice");
    let moved = file.parent().unwrap().join("nekooffice-moved");
    std::fs::rename(&root_path, &moved).expect("move root");
    assert!(matches!(
        port.confirm_published(
            &HistoryConfirmRequest {
                root_epoch: request.root_epoch,
                staged: staged.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryConfirmOutcome::StaleRoot
    ));
    let stale_list = port.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(stale_list, HistoryListOutcome::StaleRoot));
    let stale_read = port.read_version(
        &HistoryReadRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            document_key: staged.document_key.clone(),
            version_id: staged.version_id.clone(),
        },
        &CancelFlag::new(),
    );
    assert!(matches!(stale_read, HistoryReadOutcome::StaleRoot));
    assert!(matches!(
        port.reconcile(
            &HistoryReconcileRequest {
                root_epoch: request.root_epoch,
                target: request.target.clone(),
                baseline: request.baseline.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryReconcileOutcome::StaleRoot
    ));
    let pending = moved.join(format!(
        "history/v1/docs/{}/pending/{}.nhv",
        staged.document_key.as_str(),
        staged.version_id.as_str()
    ));
    assert!(pending.exists(), "stale confirm must retain pending");
    std::fs::rename(&moved, &root_path).expect("restore root");
    // Reopen after genuine drop/restart: confirmed scenario persists.
    let restarted = root.save_history_port().expect("restart");
    assert!(matches!(
        restarted.confirm_published(
            &HistoryConfirmRequest {
                root_epoch: request.root_epoch,
                staged: staged.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryConfirmOutcome::Committed { .. }
    ));
    let restarted2 = root.save_history_port().expect("restart2");
    let listed = match restarted2.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    ) {
        HistoryListOutcome::Listed(entries) => entries,
        other => panic!("list: {other:?}"),
    };
    assert_eq!(listed.len(), 1);
    // Confirm-after stale root: list still refuses and confirmed record persists.
    std::fs::rename(&root_path, &moved).expect("move root2");
    assert!(matches!(
        restarted2.list(
            &HistoryListRequest {
                root_epoch: request.root_epoch,
                target: request.target.clone(),
                baseline: request.baseline.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryListOutcome::StaleRoot
    ));
    assert!(
        moved
            .join(format!(
                "history/v1/docs/{}/ordinary/{}.nhv",
                staged.document_key.as_str(),
                staged.version_id.as_str()
            ))
            .exists()
    );
    std::fs::rename(&moved, &root_path).expect("restore root2");
}

#[test]
fn symlink_record_and_bad_mode_are_rejected_and_traversal_ids_are_impossible() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged: staged.clone(),
        },
        &CancelFlag::new(),
    );
    let ordinary = file.parent().unwrap().join(format!(
        "nekooffice/history/v1/docs/{}/ordinary",
        staged.document_key.as_str()
    ));
    let record = ordinary.join(format!("{}.nhv", staged.version_id.as_str()));
    std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o644)).expect("mode");
    assert!(matches!(
        port.list(
            &HistoryListRequest {
                root_epoch: request.root_epoch,
                target: request.target.clone(),
                baseline: request.baseline.clone(),
            },
            &CancelFlag::new()
        ),
        HistoryListOutcome::Failed
    ));
    std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o600)).expect("mode");
    let link = ordinary.join("link.md");
    std::os::unix::fs::symlink(&record, &link).expect("symlink");
    let record_link = ordinary.join(format!(
        "{}.nhv",
        nekooffice_storage::save_history::HistoryVersionId::new(
            "00000000000000000002-00000000000000000000000000000000"
        )
        .unwrap()
        .as_str()
    ));
    std::fs::rename(&link, &record_link).expect("rename symlink");
    assert!(matches!(
        port.list(
            &HistoryListRequest {
                root_epoch: request.root_epoch,
                target: request.target,
                baseline: request.baseline,
            },
            &CancelFlag::new()
        ),
        HistoryListOutcome::Failed
    ));
    assert!(nekooffice_storage::save_history::HistoryVersionId::new("../escape").is_none());
    assert!(nekooffice_storage::save_history::HistoryDocumentKey::new("a/b").is_none());
}

#[test]
fn read_over_eight_mib_history_record_is_rejected_before_restore() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged: staged.clone(),
        },
        &CancelFlag::new(),
    );
    let payload = vec![b'a'; crate::MAX_SELECTED_FILE_BYTES + 1];
    let fp = super::super::codec::content_fingerprint(&payload);
    let big_id = nekooffice_storage::save_history::HistoryVersionId::new(
        "00000000000000000002-00000000000000000000000000000000",
    )
    .unwrap();
    let meta = super::super::codec::RecordMeta {
        document_key: staged.document_key.clone(),
        version_id: big_id.clone(),
        path_key: staged.path_key.clone(),
        binding_id: staged.binding_id.clone(),
        sequence: 2,
        captured_at_ms: 1,
        old_fp: staged.old_fingerprint.0.clone(),
        candidate_fp: staged.candidate_fingerprint.0.clone(),
        bytes_len: payload.len() as u64,
        content_fp: fp.0.clone(),
        attempt: 1,
    };
    let ordinary = file.parent().unwrap().join(format!(
        "nekooffice/history/v1/docs/{}/ordinary",
        staged.document_key.as_str()
    ));
    let path = ordinary.join(format!("{}.nhv", big_id.as_str()));
    let raw = super::super::codec::encode_record(&meta, &payload).expect("encode big");
    std::fs::write(&path, raw).expect("write big");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("mode");
    assert!(matches!(
        port.read_version(
            &HistoryReadRequest {
                root_epoch: request.root_epoch,
                target: request.target,
                document_key: staged.document_key,
                version_id: big_id,
            },
            &CancelFlag::new()
        ),
        HistoryReadOutcome::TooLarge
    ));
}

#[test]
fn repeated_nonce_attempts_allocate_distinct_version_ids() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    let first = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("first: {other:?}"),
    };
    let _ = port.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request.root_epoch,
            staged: first.clone(),
        },
        &CancelFlag::new(),
    );
    let second = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("second: {other:?}"),
    };
    assert_ne!(first.version_id, second.version_id);
    assert!(second.sequence > first.sequence);
}

#[path = "maintenance_tests.rs"]
mod maintenance;
