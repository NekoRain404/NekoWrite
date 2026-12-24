use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);

use nekooffice_platform::{
    LinuxVerifiedRootPort, SelectedFileTarget, TrashCaptureOutcome, TrashCaptureRequest,
    TrashDeleteOutcome, TrashListOutcome, TrashRestoreOutcome, TrashRetireOutcome,
    VerificationGeneration, VerifiedRoot, VerifiedRootOutcome, VerifiedRootPort,
};
use nekooffice_storage::fresh_root::CancelFlag;

fn temp_base(label: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("apps/desktop/src-tauri/target/trash-tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    std::fs::canonicalize(&p).unwrap()
}

fn request(base: &Path) -> nekooffice_storage::fresh_root::FreshRootRequest {
    let target = base.join("data");
    let raw = target.as_os_str().as_bytes();
    let mut record = Vec::new();
    record.extend_from_slice(b"NKOROOT\0");
    record.extend_from_slice(&1u16.to_be_bytes());
    record.push(1);
    record.push(0);
    record.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    record.extend_from_slice(raw);
    nekooffice_storage::fresh_root::FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("data"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .unwrap()
}

fn fixture() -> (VerifiedRoot, PathBuf) {
    let base = temp_base("flow");
    let generation = VerificationGeneration::new(1).unwrap();
    let root = match LinuxVerifiedRootPort::new().create_fresh(
        &request(&base),
        generation,
        &CancelFlag::new(),
    ) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("root outcome: {other:?}"),
    };
    let root_path = base.join("data");
    std::fs::write(root_path.join("note.md"), b"hello").unwrap();
    std::fs::set_permissions(
        root_path.join("note.md"),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .unwrap();
    (root, root_path)
}

#[test]
fn move_list_restore_round_trip() {
    let (root, root_path) = fixture();
    let port = root.trash_port();
    let target =
        SelectedFileTarget::new(root_path.join("note.md").as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            target,
            document_id: Some("d1".into()),
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(c) => c,
        TrashCaptureOutcome::Refused(e) => panic!("capture refused: {e:?}"),
        TrashCaptureOutcome::Unknown(_) => panic!("capture unknown"),
    };
    assert_eq!(std::fs::read(root_path.join("note.md")).unwrap(), b"hello");
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    assert!(!root_path.join("note.md").exists());
    let list = match port
        .list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap())
    {
        TrashListOutcome::Listed(v) => v,
        _ => panic!("unexpected outcome"),
    };
    assert_eq!(list.len(), 1);
    assert!(list[0].can_restore);
    let restored = port.restore(
        &list[0].id,
        nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
        &CancelFlag::new(),
    );
    assert_eq!(
        restored,
        TrashRestoreOutcome::Restored {
            entry_id: list[0].id.clone()
        }
    );
    assert_eq!(std::fs::read(root_path.join("note.md")).unwrap(), b"hello");
    assert_eq!(
        std::fs::metadata(root_path.join("note.md"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn restore_refuses_existing_without_overwrite() {
    let (root, root_path) = fixture();
    let port = root.trash_port();
    let target =
        SelectedFileTarget::new(root_path.join("note.md").as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(c) => c,
        TrashCaptureOutcome::Refused(e) => panic!("capture refused: {e:?}"),
        TrashCaptureOutcome::Unknown(_) => panic!("capture unknown"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    std::fs::write(root_path.join("note.md"), b"new").unwrap();
    let id = match port
        .list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap())
    {
        TrashListOutcome::Listed(v) => v[0].id.clone(),
        _ => unreachable!(),
    };
    assert_eq!(
        port.restore(
            &id,
            nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            &CancelFlag::new()
        ),
        TrashRestoreOutcome::Refused(nekooffice_platform::TrashRefusal::Exists)
    );
    assert_eq!(std::fs::read(root_path.join("note.md")).unwrap(), b"new");
}

#[test]
fn permanent_delete_confirms_and_removes() {
    let (root, root_path) = fixture();
    let port = root.trash_port();
    let target =
        SelectedFileTarget::new(root_path.join("note.md").as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(c) => c,
        TrashCaptureOutcome::Refused(e) => panic!("capture refused: {e:?}"),
        TrashCaptureOutcome::Unknown(_) => panic!("capture unknown"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    let id = match port
        .list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap())
    {
        TrashListOutcome::Listed(v) => v[0].id.clone(),
        _ => unreachable!(),
    };
    assert_eq!(
        port.delete_permanently(
            &id,
            nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            &CancelFlag::new()
        ),
        TrashDeleteOutcome::Deleted { entry_id: id }
    );
    assert!(
        matches!(port.list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap()), TrashListOutcome::Listed(v) if v.is_empty())
    );
    assert_eq!(std::fs::read(root_path.join("note.md")).ok(), None);
}

#[test]
fn captured_without_retire_intent_is_cleaned_while_source_remains() {
    let (root, root_path) = fixture();
    let port = root.trash_port();
    let target =
        SelectedFileTarget::new(root_path.join("note.md").as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap(),
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(c) => c,
        _ => panic!("capture refused"),
    };
    // The opaque proof owns the single-transaction barrier until retire or drop.
    assert!(matches!(
        port.list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap()),
        TrashListOutcome::Refused(nekooffice_platform::TrashRefusal::Busy)
    ));
    drop(captured);
    let list = match port
        .list(nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap())
    {
        TrashListOutcome::Listed(v) => v,
        _ => panic!("list"),
    };
    assert!(
        list.is_empty(),
        "captured entry without retire intent is not listed"
    );
    assert_eq!(std::fs::read(root_path.join("note.md")).unwrap(), b"hello");
}

#[test]
fn retire_intent_with_invalid_quarantine_persists_attention_and_keeps_both_files() {
    use nekooffice_storage::trash::*;
    use sha2::{Digest as ShaDigest, Sha256};
    use std::os::unix::fs::MetadataExt;

    let (root, root_path) = fixture();
    let source = root_path.join("note.md");
    let data = std::fs::read(&source).unwrap();
    let md = std::fs::metadata(&source).unwrap();
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&hasher.finalize());
    let source_id = SourceIdentity {
        dev: md.dev(),
        ino: md.ino(),
        size: md.size(),
        mode: md.mode() & 0o7777,
        mtime_nanos: i128::from(md.mtime()) * 1_000_000_000 + i128::from(md.mtime_nsec()),
    };
    let entries = root_path.join("trash/v1/entries");
    std::fs::create_dir_all(&entries).unwrap();
    let mut perms = std::fs::metadata(root_path.join("trash"))
        .unwrap()
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o700);
    std::fs::set_permissions(root_path.join("trash"), perms).unwrap();
    for dir in ["trash/v1", "trash/v1/entries", "trash/v1/staging"] {
        std::fs::create_dir_all(root_path.join(dir)).unwrap();
        let mut p = std::fs::metadata(root_path.join(dir))
            .unwrap()
            .permissions();
        p.set_mode(0o700);
        std::fs::set_permissions(root_path.join(dir), p).unwrap();
    }
    let id = "aa11bb22cc33dd44";
    let entry = entries.join(id);
    std::fs::create_dir(&entry).unwrap();
    let mut p = std::fs::metadata(&entry).unwrap().permissions();
    p.set_mode(0o700);
    std::fs::set_permissions(&entry, p).unwrap();
    let meta = TrashMeta {
        schema: TRASH_SCHEMA,
        entry_id: id.into(),
        data_root: RootIdentity {
            dev: root.identity().dev(),
            ino: root.identity().ino(),
        },
        euid: rustix::process::geteuid().as_raw(),
        original_parent: vec![],
        original_leaf: PathBytes::from_bytes(b"note.md"),
        parent_identity: None,
        document_id: None,
        display_name: "note.md".into(),
        deleted_at_unix_secs: 1,
        source: source_id.clone(),
        payload_len: data.len() as u64,
        payload_sha256: Digest::from_bytes(&digest),
        xattrs: Vec::new(),
    };
    let view = TrashView {
        meta: meta.clone(),
        state: TrashState::Captured,
        attention: None,
        quarantine: None,
        published_target_identity: None,
        restore_intent: None,
        created_dirs: Vec::new(),
    };
    let intent = encode_next(
        &view,
        1,
        &TrashRecord::RetireIntent {
            quarantine_name: PathBytes::from_bytes(b".nko-trash-quarantine-bad"),
            source: source_id,
            content_sha256: Digest::from_bytes(&digest),
        },
    )
    .unwrap();
    let journal = format!("{}{}", encode_initial(&meta).unwrap(), intent);
    std::fs::write(entry.join("journal"), journal).unwrap();
    std::fs::write(entry.join("payload"), &data).unwrap();
    std::fs::write(root_path.join(".nko-trash-quarantine-bad"), b"changed").unwrap();
    for f in [
        entry.join("journal"),
        entry.join("payload"),
        root_path.join(".nko-trash-quarantine-bad"),
    ] {
        let mut p = std::fs::metadata(&f).unwrap().permissions();
        p.set_mode(0o600);
        std::fs::set_permissions(&f, p).unwrap();
    }
    let port = root.trash_port();
    let epoch = nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap();
    assert_eq!(
        port.recover(epoch),
        nekooffice_platform::TrashRecoverOutcome::NeedsAttention
    );
    assert!(source.exists());
    assert!(root_path.join(".nko-trash-quarantine-bad").exists());
    assert!(entry.join("payload").exists());
    let journal = std::fs::read_to_string(entry.join("journal")).unwrap();
    assert!(journal.contains("NeedsAttention"));
    let list = match port.list(epoch) {
        TrashListOutcome::Listed(v) => v,
        _ => panic!("list"),
    };
    assert_eq!(list.len(), 1);
    assert!(!list[0].can_restore && !list[0].can_delete);
    assert!(list[0].attention.is_some());
}

#[test]
fn user_0644_source_is_accepted_and_fifo_is_rejected_without_blocking_or_removing() {
    let (root, root_path) = fixture();
    let port = root.trash_port();
    let epoch = nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap();
    let source = root_path.join("note.md");
    let mut p = std::fs::metadata(&source).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    p.set_mode(0o644);
    std::fs::set_permissions(&source, p).unwrap();
    let target = SelectedFileTarget::new(source.as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: epoch,
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(captured) => captured,
        other => panic!("0644 source must be accepted: {other:?}"),
    };
    assert!(source.exists());
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    assert!(!source.exists());
    let id = match port.list(epoch) {
        TrashListOutcome::Listed(entries) => entries[0].id.clone(),
        other => panic!("list after 0644 move: {other:?}"),
    };
    assert_eq!(
        port.restore(&id, epoch, &CancelFlag::new()),
        TrashRestoreOutcome::Restored { entry_id: id }
    );
    assert_eq!(std::fs::read(&source).unwrap(), b"hello");
    assert_eq!(
        std::fs::metadata(&source).unwrap().permissions().mode() & 0o7777,
        0o644
    );
    std::fs::remove_file(&source).unwrap();
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        &source,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .unwrap();
    let target = SelectedFileTarget::new(source.as_os_str().to_os_string()).unwrap();
    assert!(matches!(
        port.capture(
            TrashCaptureRequest {
                root_epoch: epoch,
                target,
                document_id: None
            },
            &CancelFlag::new()
        ),
        TrashCaptureOutcome::Refused(nekooffice_platform::TrashRefusal::Unsafe)
    ));
    assert!(source.exists());
}

#[test]
fn restore_recreates_missing_directories_with_persisted_identities() {
    let (root, root_path) = fixture();
    let docs = root_path.join("docs");
    std::fs::create_dir(&docs).unwrap();
    let mut p = std::fs::metadata(&docs).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    p.set_mode(0o700);
    std::fs::set_permissions(&docs, p).unwrap();
    let file = docs.join("note.md");
    std::fs::rename(root_path.join("note.md"), &file).unwrap();
    let port = root.trash_port();
    let epoch = nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap();
    let target = SelectedFileTarget::new(file.as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: epoch,
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(c) => c,
        _ => panic!("capture"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    std::fs::remove_dir(&docs).unwrap();
    let id = match port.list(epoch) {
        TrashListOutcome::Listed(v) => v[0].id.clone(),
        _ => panic!("list"),
    };
    assert_eq!(
        port.restore(&id, epoch, &CancelFlag::new()),
        TrashRestoreOutcome::Restored {
            entry_id: id.clone()
        }
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"hello");
    let journal =
        std::fs::read_to_string(root_path.join(format!("trash/v1/entries/{id}/journal"))).unwrap();
    assert!(journal.contains("RestoreDirsCreated"));
}

#[test]
fn cross_filesystem_capture_restore_if_user_namespace_available() {
    if std::env::var_os("NKO_TRASH_CROSS_FS_CHILD").is_some() {
        cross_filesystem_child();
        return;
    }
    let available = std::process::Command::new("unshare")
        .args(["-r", "-m", "true"])
        .status()
        .is_ok_and(|status| status.success());
    if !available {
        eprintln!("environment blocker: unshare -r -m unavailable; real cross-FS test was not run");
        return;
    }
    let exe = std::env::current_exe().expect("test exe");
    let output = std::process::Command::new("unshare")
        .args([
            "-r",
            "-m",
            exe.to_str().expect("utf8 exe"),
            "--exact",
            "cross_filesystem_capture_restore_if_user_namespace_available",
            "--nocapture",
        ])
        .env("NKO_TRASH_CROSS_FS_CHILD", "1")
        .output()
        .expect("spawn unshare child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "cross-FS child failed: stdout={stdout} stderr={stderr}"
    );
    if stdout.contains("environment blocker") || stderr.contains("environment blocker") {
        eprintln!("environment blocker: real cross-FS child skipped: {stdout}{stderr}");
        return;
    }
    assert!(
        stdout.contains("cross-fs-verified"),
        "cross-FS child did not report verification: {stdout}{stderr}"
    );
}

fn cross_filesystem_child() {
    use std::os::unix::fs::MetadataExt;
    let (root, root_path) = fixture();
    let cross = root_path.join("cross");
    std::fs::create_dir(&cross).expect("cross dir");
    std::fs::set_permissions(&cross, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("cross mode");
    let mount = std::process::Command::new("mount")
        .args(["-t", "tmpfs", "tmpfs"])
        .arg(&cross)
        .status()
        .expect("run mount");
    if !mount.success() {
        eprintln!("environment blocker: mount tmpfs inside user namespace failed");
        return;
    }
    // tmpfs root defaults to 1777; the trash contract requires owner-only 0700.
    std::fs::set_permissions(&cross, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("tmpfs cross mode");
    let source = cross.join("note.md");
    std::fs::write(&source, b"cross-device").expect("write source");
    std::fs::set_permissions(&source, std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .expect("source mode");
    let source_dev = std::fs::metadata(&source).expect("source stat").dev();
    let port = root.trash_port();
    let epoch = nekooffice_platform::TrashRootEpoch::new(root.generation().get()).unwrap();
    let target = SelectedFileTarget::new(source.as_os_str().to_os_string()).unwrap();
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: epoch,
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(captured) => captured,
        other => panic!("cross-FS capture refused: {other:?}"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    assert!(!source.exists());
    let id = match port.list(epoch) {
        TrashListOutcome::Listed(entries) => entries[0].id.clone(),
        other => panic!("cross-FS list refused: {other:?}"),
    };
    let payload = root_path.join("trash/v1/entries").join(&id).join("payload");
    let payload_dev = std::fs::metadata(&payload).expect("payload stat").dev();
    assert_ne!(
        source_dev, payload_dev,
        "test did not actually cross filesystems"
    );
    assert_eq!(
        port.restore(&id, epoch, &CancelFlag::new()),
        TrashRestoreOutcome::Restored {
            entry_id: id.clone()
        }
    );
    assert_eq!(std::fs::read(&source).unwrap(), b"cross-device");
    assert_eq!(
        std::fs::metadata(&source).expect("restored stat").dev(),
        source_dev
    );
    println!("cross-fs-verified");
}
