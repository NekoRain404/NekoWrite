use super::*;

#[test]
fn xattr_and_default_acl_reject_fail_closed() {
    use std::process::Command;
    use std::sync::atomic::Ordering;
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
    crate::linux_save_history::store::FAIL_XATTR.store(true, Ordering::SeqCst);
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
    crate::linux_save_history::store::FAIL_XATTR.store(false, Ordering::SeqCst);
    let record = file.parent().unwrap().join(format!(
        "nekooffice/history/v1/docs/{}/ordinary/{}.nhv",
        staged.document_key.as_str(),
        staged.version_id.as_str()
    ));
    let set = Command::new("setfattr")
        .args(["-n", "user.nko-test", "-v", "1"])
        .arg(&record)
        .status();
    if set.is_ok_and(|status| status.success()) {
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
        assert!(matches!(
            port.read_version(
                &HistoryReadRequest {
                    root_epoch: request.root_epoch,
                    target: request.target.clone(),
                    document_key: staged.document_key.clone(),
                    version_id: staged.version_id.clone(),
                },
                &CancelFlag::new()
            ),
            HistoryReadOutcome::Failed
        ));
    }
    let root_dir = file.parent().unwrap().join("nekooffice");
    let root_xattr = Command::new("setfattr")
        .args(["-n", "user.nko-root-test", "-v", "1"])
        .arg(&root_dir)
        .status();
    if root_xattr.is_ok_and(|status| status.success()) {
        assert!(matches!(
            port.list(
                &HistoryListRequest {
                    root_epoch: request.root_epoch,
                    target: request.target.clone(),
                    baseline: request.baseline.clone(),
                },
                &CancelFlag::new()
            ),
            HistoryListOutcome::StaleRoot
        ));
    }

    let (_root2, file2) = fixture();
    let root2 = _root2.save_history_port().expect("port2");
    let (request2, _) = setup_old(root2.as_ref(), &_root2, &file2);
    let staged2 = match root2.capture_old_version(&request2, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture2: {other:?}"),
    };
    let _ = root2.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: request2.root_epoch,
            staged: staged2.clone(),
        },
        &CancelFlag::new(),
    );
    let ordinary_dir = file2.parent().unwrap().join(format!(
        "nekooffice/history/v1/docs/{}/ordinary",
        staged2.document_key.as_str()
    ));
    let acl = Command::new("setfacl")
        .args(["-d", "-m", "u::rwx"])
        .arg(&ordinary_dir)
        .status();
    if acl.is_ok_and(|status| status.success()) {
        assert!(matches!(
            root2.list(
                &HistoryListRequest {
                    root_epoch: request2.root_epoch,
                    target: request2.target.clone(),
                    baseline: request2.baseline.clone(),
                },
                &CancelFlag::new()
            ),
            HistoryListOutcome::Failed
        ));
    }
}

#[test]
fn prune_success_keeps_ten_after_restart() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("port");
    let (request, _) = setup_old(port.as_ref(), &root, &file);
    for index in 0..12u8 {
        let staged = match port.capture_old_version(
            &HistoryCaptureRequest {
                nonce: [index + 5; 16],
                attempt: 40 + u64::from(index),
                ..request.clone()
            },
            &CancelFlag::new(),
        ) {
            HistoryCaptureOutcome::Staged(staged) => staged,
            other => panic!("capture {index}: {other:?}"),
        };
        let _ = port.confirm_published(
            &HistoryConfirmRequest {
                root_epoch: request.root_epoch,
                staged,
            },
            &CancelFlag::new(),
        );
    }
    let listed = match port.list(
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
    assert_eq!(listed.len(), 10);
    let restarted = root.save_history_port().expect("restart");
    let listed = match restarted.list(
        &HistoryListRequest {
            root_epoch: request.root_epoch,
            target: request.target,
            baseline: request.baseline,
        },
        &CancelFlag::new(),
    ) {
        HistoryListOutcome::Listed(entries) => entries,
        other => panic!("list2: {other:?}"),
    };
    assert_eq!(listed.len(), 10);
}
