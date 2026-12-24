//! Barrier, security-boundary and lifecycle tests for the recycle-bin port.

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use nekooffice_storage::fresh_root::CancelFlag;

use super::test_support::fixture as new_fixture;
use super::{
    TrashCaptureOutcome, TrashDeleteOutcome, TrashListOutcome, TrashRecoverOutcome, TrashRefusal,
    TrashRestoreOutcome, TrashRetireOutcome,
};

fn set_xattr(path: &std::path::Path, name: &str, value: &str) -> bool {
    Command::new("setfattr")
        .args(["-n", name, "-v", value])
        .arg(path)
        .status()
        .is_ok_and(|status| status.success())
}

fn set_default_acl(path: &std::path::Path) -> bool {
    Command::new("setfacl")
        .args(["-d", "-m", "u::rwx,u:1000:rwx,g::---,o::---,m::rwx"])
        .arg(path)
        .status()
        .is_ok_and(|status| status.success())
}

fn has_tool(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[test]
fn single_barrier_blocks_other_ports_and_recovers_after_drop() {
    let fixture = new_fixture("barrier");
    let port = fixture.port();
    let other = fixture.port();
    let target = fixture.write_file("note.md", b"hello");
    let captured = match fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    assert_eq!(
        other.list(fixture.epoch()),
        TrashListOutcome::Refused(TrashRefusal::Busy)
    );
    assert_eq!(
        other.recover(fixture.epoch()),
        TrashRecoverOutcome::Refused(TrashRefusal::Busy)
    );
    let second = fixture.write_file("second.md", b"other");
    assert!(matches!(
        fixture.capture(other.as_ref(), second),
        TrashCaptureOutcome::Refused(TrashRefusal::Busy)
    ));

    // A different root has its own single-transaction slot.
    let independent = new_fixture("barrier-independent");
    let independent_target = independent.write_file("note.md", b"hello");
    let independent_port = independent.port();
    let independent_proof = match independent.capture(independent_port.as_ref(), independent_target)
    {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("independent capture"),
    };
    drop(independent_proof);

    drop(captured);
    assert!(matches!(
        other.list(fixture.epoch()),
        TrashListOutcome::Listed(entries) if entries.is_empty()
    ));
    assert_eq!(
        std::fs::read(fixture.source_path("note.md")).unwrap(),
        b"hello"
    );
    assert!(port.recover(fixture.epoch()) == TrashRecoverOutcome::Recovered);
}

#[test]
fn recovery_sweeps_other_entries_and_never_skips_the_current_entry() {
    let fixture = new_fixture("no-skip");
    let port = fixture.port();
    let first = fixture.write_file("first.md", b"first");
    let _uncommitted = match fixture.capture(port.as_ref(), first) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    drop(_uncommitted);
    let second = fixture.write_file("second.md", b"second");
    let captured = match fixture.capture(port.as_ref(), second) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    let entries = fixture.list(port.as_ref());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].display_name, "second.md");
    assert_eq!(
        entries[0].state,
        nekooffice_storage::trash::TrashState::Retired
    );
    assert_eq!(
        std::fs::read(fixture.source_path("first.md")).unwrap(),
        b"first"
    );
    let leftovers = std::fs::read_dir(fixture.root_path.join("trash/v1/entries"))
        .unwrap()
        .count();
    assert_eq!(leftovers, 1);
}

#[test]
fn restore_refused_existing_retains_retired_entry_and_retry_succeeds() {
    let fixture = new_fixture("restore-retry");
    let id = fixture.retire_new("note.md", b"hello");
    let target = fixture.source_path("note.md");
    std::fs::write(&target, b"new").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
    let port = fixture.port();
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Refused(TrashRefusal::Exists)
    );
    let entries = fixture.list(port.as_ref());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, id);
    assert_eq!(
        entries[0].state,
        nekooffice_storage::trash::TrashState::Retired
    );
    assert!(entries[0].can_restore && entries[0].can_delete);
    assert_eq!(fixture.payload_bytes(&id).as_deref(), Some(&b"hello"[..]));
    let journal = std::fs::read_to_string(fixture.entry_dir(&id).join("journal")).unwrap();
    assert!(journal.contains("RestoreAborted"));
    assert!(journal.contains("\"Retired\""));
    std::fs::remove_file(&target).unwrap();
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Restored { entry_id: id }
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"hello");
}

#[test]
fn acl_xattr_and_payload_tampering_fail_closed() {
    if !has_tool("setfattr") || !has_tool("setfacl") {
        eprintln!("environment blocker: setfattr/setfacl unavailable; ACL/xattr tests skipped");
        return;
    }
    let fixture = new_fixture("xattr");
    let port = fixture.port();
    let _ = fixture.list(port.as_ref());
    let entries = fixture.root_path.join("trash/v1/entries");
    assert!(set_xattr(&entries, "user.neko", "1"));
    assert_eq!(
        port.list(fixture.epoch()),
        TrashListOutcome::Refused(TrashRefusal::Unsafe)
    );

    let acl = new_fixture("acl");
    let acl_port = acl.port();
    let _ = acl.list(acl_port.as_ref());
    let staging = acl.root_path.join("trash/v1/staging");
    assert!(set_default_acl(&staging));
    assert_eq!(
        acl_port.list(acl.epoch()),
        TrashListOutcome::Refused(TrashRefusal::Unsafe)
    );

    let root_xattr = new_fixture("root-xattr");
    let root_port = root_xattr.port();
    let _ = root_port.list(root_xattr.epoch());
    assert!(set_xattr(&root_xattr.root_path, "user.neko", "1"));
    assert!(matches!(
        root_port.list(root_xattr.epoch()),
        TrashListOutcome::Refused(_)
    ));

    let payload = new_fixture("payload-xattr");
    let id = payload.retire_new("note.md", b"hello");
    let payload_path = payload.entry_dir(&id).join("payload");
    assert!(set_xattr(&payload_path, "user.neko", "1"));
    let payload_port = payload.port();
    assert_eq!(
        payload_port.restore(&id, payload.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::NeedsAttention(TrashRefusal::Unsafe)
    );
    assert_eq!(payload.payload_bytes(&id).as_deref(), Some(&b"hello"[..]));
}

#[test]
fn root_loss_refuses_every_action_and_leaves_old_root_data_untouched() {
    let fixture = new_fixture("root-loss");
    let id = fixture.retire_new("note.md", b"hello");
    let old_path = fixture.base.join("old-data");
    std::fs::rename(&fixture.root_path, &old_path).unwrap();
    std::fs::create_dir(&fixture.root_path).unwrap();
    std::fs::set_permissions(&fixture.root_path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let port = fixture.port();
    assert_eq!(
        port.list(fixture.epoch()),
        TrashListOutcome::Refused(TrashRefusal::StaleRoot)
    );
    assert_eq!(
        port.recover(fixture.epoch()),
        TrashRecoverOutcome::Refused(TrashRefusal::StaleRoot)
    );
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Refused(TrashRefusal::StaleRoot)
    );
    assert_eq!(
        port.delete_permanently(&id, fixture.epoch(), &CancelFlag::new()),
        TrashDeleteOutcome::Refused(TrashRefusal::StaleRoot)
    );
    let target = fixture.write_file("fresh.md", b"fresh");
    assert_eq!(
        fixture.capture(port.as_ref(), target),
        TrashCaptureOutcome::Refused(TrashRefusal::StaleRoot)
    );
    assert_eq!(
        std::fs::read(old_path.join("trash/v1/entries").join(&id).join("payload")).unwrap(),
        b"hello"
    );
    assert!(
        !fixture.root_path.join("trash").exists(),
        "stale port must not touch the replacement root"
    );
}

#[test]
fn cancel_before_commit_keeps_source_and_delete_cancel_keeps_entry() {
    let fixture = new_fixture("cancel");
    let port = fixture.port();
    let target = fixture.write_file("note.md", b"hello");
    let cancelled = CancelFlag::new();
    cancelled.cancel();
    assert_eq!(
        port.capture(
            super::TrashCaptureRequest {
                root_epoch: fixture.epoch(),
                target: target.clone(),
                document_id: None
            },
            &cancelled
        ),
        TrashCaptureOutcome::Refused(TrashRefusal::Cancelled)
    );
    assert_eq!(
        std::fs::read(fixture.source_path("note.md")).unwrap(),
        b"hello"
    );
    let captured = match fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    assert_eq!(
        port.retire(captured, &cancelled),
        TrashRetireOutcome::Refused(TrashRefusal::Cancelled)
    );
    assert_eq!(
        std::fs::read(fixture.source_path("note.md")).unwrap(),
        b"hello"
    );
    let id = fixture.retire_new("second.md", b"second");
    assert_eq!(
        port.delete_permanently(&id, fixture.epoch(), &cancelled),
        TrashDeleteOutcome::Refused(TrashRefusal::Cancelled)
    );
    assert!(fixture.payload_bytes(&id).is_some());
}

#[test]
fn permission_loss_on_payload_refuses_restore_without_deleting_anything() {
    let fixture = new_fixture("permission-loss");
    let id = fixture.retire_new("note.md", b"hello");
    let payload = fixture.entry_dir(&id).join("payload");
    std::fs::set_permissions(&payload, std::fs::Permissions::from_mode(0o000)).unwrap();
    let port = fixture.port();
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::NeedsAttention(TrashRefusal::Unavailable)
    );
    assert!(payload.exists());
    assert!(!fixture.source_path("note.md").exists());
    std::fs::set_permissions(&payload, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Restored { entry_id: id }
    );
    assert_eq!(
        std::fs::read(fixture.source_path("note.md")).unwrap(),
        b"hello"
    );
}

#[test]
fn append_record_rejects_illegal_transition_and_writes_nothing() {
    use nekooffice_storage::trash::TrashRecord;
    use std::os::fd::OwnedFd;

    let fixture = new_fixture("append-illegal");
    let target = fixture.write_file("note.md", b"hello");
    let port = fixture.port();
    let captured = match fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    let id = captured.entry_id().to_owned();
    drop(captured);
    let entry_file = std::fs::File::open(fixture.entry_dir(&id)).unwrap();
    let entry: OwnedFd = entry_file.into();
    let (_, view, seq) = super::root::open_journal(&entry).unwrap();
    assert_eq!(view.state, nekooffice_storage::trash::TrashState::Captured);
    let before = std::fs::read(fixture.entry_dir(&id).join("journal")).unwrap();
    let result = super::root::append_record(&entry, &view, seq, &TrashRecord::Retired);
    assert!(result.is_err(), "Captured -> Retired must be rejected");
    let after = std::fs::read(fixture.entry_dir(&id).join("journal")).unwrap();
    assert_eq!(before, after, "rejected transition must write no bytes");
    let _ = fixture.port().recover(fixture.epoch());
}

#[test]
fn user_xattrs_are_accepted_while_private_payload_and_journal_modes_stay_strict() {
    if !has_tool("setfattr") {
        eprintln!("environment blocker: setfattr unavailable; user-xattr acceptance skipped");
    } else {
        let fixture = new_fixture("user-xattr");
        let target = fixture.write_file("note.md", b"hello");
        let path = fixture.source_path("note.md");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(set_xattr(&path, "user.neko", "keep"));
        let port = fixture.port();
        let captured = match fixture.capture(port.as_ref(), target) {
            TrashCaptureOutcome::Captured(captured) => captured,
            other => panic!("0644 + user xattr source must be accepted: {other:?}"),
        };
        assert_eq!(
            port.retire(captured, &CancelFlag::new()),
            TrashRetireOutcome::Retired
        );
        let id = match port.list(fixture.epoch()) {
            TrashListOutcome::Listed(entries) => entries[0].id.clone(),
            other => panic!("list: {other:?}"),
        };
        assert_eq!(
            port.restore(&id, fixture.epoch(), &CancelFlag::new()),
            TrashRestoreOutcome::Restored { entry_id: id }
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
            0o644
        );
        let file = std::fs::File::open(&path).unwrap();
        let mut buffer = [0u8; 16];
        let read = rustix::fs::fgetxattr(&file, "user.neko", &mut buffer[..]).unwrap();
        assert_eq!(&buffer[..read], b"keep");
    }

    let fixture = new_fixture("private-payload-mode");
    let id = fixture.retire_new("note.md", b"hello");
    let payload = fixture.entry_dir(&id).join("payload");
    std::fs::set_permissions(&payload, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        fixture
            .port()
            .restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::NeedsAttention(TrashRefusal::Unsafe)
    );
    assert!(payload.exists());

    let fixture = new_fixture("private-journal-mode");
    let id = fixture.retire_new("note.md", b"hello");
    let journal = fixture.entry_dir(&id).join("journal");
    std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o644)).unwrap();
    let entries = fixture.list(fixture.port().as_ref());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, id);
    assert_eq!(
        entries[0].state,
        nekooffice_storage::trash::TrashState::NeedsAttention
    );
    assert!(!entries[0].can_restore && !entries[0].can_delete);
    assert!(fixture.payload_bytes(&id).is_some());
}
