//! Crash/fault coverage for published restore metadata verification and repair.

use std::panic::{AssertUnwindSafe, catch_unwind};

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::TrashState;

use super::fault;
use super::test_support::{Fixture, fixture as new_fixture};
use super::{
    TrashCaptureOutcome, TrashListOutcome, TrashRecoverOutcome, TrashRestoreOutcome,
    TrashRetireOutcome,
};

const SOURCE: &[u8] = b"hello-crash-matrix";

fn restore_metadata_fixture(label: &str) -> (Fixture, String) {
    use std::os::unix::fs::PermissionsExt;
    let fixture = new_fixture(label);
    let target = fixture.write_file("note.md", SOURCE);
    let path = fixture.source_path("note.md");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    rustix::fs::setxattr(&path, "user.note", b"keep", rustix::fs::XattrFlags::empty()).unwrap();
    let port = fixture.port();
    let captured = match fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        other => panic!("metadata capture refused: {other:?}"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    let id = match port.list(fixture.epoch()) {
        TrashListOutcome::Listed(entries) => entries[0].id.clone(),
        other => panic!("metadata list refused: {other:?}"),
    };
    (fixture, id)
}

fn assert_restored_metadata(fixture: &Fixture) {
    use std::os::unix::fs::PermissionsExt;
    let path = fixture.source_path("note.md");
    assert_eq!(std::fs::read(&path).unwrap(), SOURCE);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
        0o644
    );
    let file = std::fs::File::open(&path).unwrap();
    let size = rustix::fs::fgetxattr_query(&file, "user.note").unwrap();
    let mut value = vec![0u8; size];
    let read = rustix::fs::fgetxattr(&file, "user.note", &mut value[..]).unwrap();
    assert_eq!(&value[..read], b"keep");
}

#[test]
fn restore_preserves_mode_and_user_xattr_and_removes_payload_only_after_confirmation() {
    fault::reset();
    let (fixture, id) = restore_metadata_fixture("restore-metadata-ok");
    let outcome = fixture
        .port()
        .restore(&id, fixture.epoch(), &CancelFlag::new());
    assert_eq!(
        outcome,
        TrashRestoreOutcome::Restored {
            entry_id: id.clone()
        }
    );
    assert_restored_metadata(&fixture);
    assert!(
        fixture.payload_bytes(&id).is_none(),
        "payload removal happens after verified publication"
    );
    let journal = std::fs::read_to_string(fixture.entry_dir(&id).join("journal")).unwrap();
    assert!(journal.contains("RestorePublished"));
    assert!(journal.contains("Restored"));
    fault::reset();
}

#[test]
fn restore_crash_after_rename_or_xattrs_repairs_metadata_and_keeps_payload_until_confirmed() {
    fault::reset();
    let (baseline, baseline_id) = restore_metadata_fixture("restore-metadata-trace");
    fault::start_trace();
    let outcome = baseline
        .port()
        .restore(&baseline_id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    assert_eq!(
        outcome,
        TrashRestoreOutcome::Restored {
            entry_id: baseline_id
        }
    );
    let points = [
        "restore.publish_rename.rename.after",
        "restore.metadata.before_apply",
        "restore.metadata.after_xattrs",
    ];
    for point in points {
        let index = trace
            .iter()
            .position(|entry| entry.contains(point))
            .unwrap_or_else(|| panic!("missing restore metadata trace point {point}: {trace:?}"));
        let (fixture, id) = restore_metadata_fixture(&format!("restore-metadata-crash-{index}"));
        fault::clear_faults();
        fault::crash_at(index);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ = fixture
                .port()
                .restore(&id, fixture.epoch(), &CancelFlag::new());
        }));
        fault::clear_faults();
        assert!(
            fixture.payload_bytes(&id).is_some(),
            "payload kept before recovery"
        );
        assert!(
            fixture.source_path("note.md").exists(),
            "target exists after rename crash"
        );
        let crashed_journal =
            std::fs::read_to_string(fixture.entry_dir(&id).join("journal")).unwrap();
        assert!(!crashed_journal.contains("RestorePublished"));
        assert!(!crashed_journal.contains("\"kind\":\"Restored\""));
        let outcome = fixture.port().recover(fixture.epoch());
        assert_eq!(
            outcome,
            TrashRecoverOutcome::Recovered,
            "repair after {point}"
        );
        assert_restored_metadata(&fixture);
        assert!(fixture.payload_bytes(&id).is_none());
        assert!(
            !fixture.entry_dir(&id).exists(),
            "confirmed terminal entry is cleaned after recovery"
        );
    }
    fault::reset();
}

#[test]
fn metadata_apply_failures_keep_payload_until_verified_recovery() {
    fault::reset();
    let (baseline, baseline_id) = restore_metadata_fixture("metadata-failure-trace");
    fault::start_trace();
    let _ = baseline
        .port()
        .restore(&baseline_id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    let failure_points = [
        "restore.metadata.xattr_set.before",
        "restore.metadata.fchmod.before",
        "restore.metadata.metadata_fsync.before",
    ];
    for point in failure_points {
        let index = trace
            .iter()
            .position(|entry| entry.contains(point))
            .unwrap_or_else(|| panic!("missing metadata failure point {point}: {trace:?}"));
        let (fixture, id) = restore_metadata_fixture(&format!("metadata-fail-{index}"));
        fault::clear_faults();
        fault::fail_at(index);
        let outcome = fixture
            .port()
            .restore(&id, fixture.epoch(), &CancelFlag::new());
        fault::clear_faults();
        assert!(
            matches!(
                outcome,
                TrashRestoreOutcome::Unknown | TrashRestoreOutcome::NeedsAttention(_)
            ),
            "{point} must never report success: {outcome:?}"
        );
        assert!(fixture.payload_bytes(&id).is_some());
        let journal = std::fs::read_to_string(fixture.entry_dir(&id).join("journal")).unwrap();
        assert!(!journal.contains("RestorePublished"));
        assert!(!journal.contains("\"kind\":\"Restored\""));

        let recovered = fixture.port().recover(fixture.epoch());
        assert_eq!(
            recovered,
            TrashRecoverOutcome::Recovered,
            "cleared {point} can be repaired by recovery"
        );
        assert_restored_metadata(&fixture);
        assert!(fixture.payload_bytes(&id).is_none());
        assert!(
            !fixture.entry_dir(&id).exists(),
            "confirmed terminal entry is cleaned after recovery"
        );
    }
    fault::reset();
}

#[test]
fn recovery_cannot_apply_metadata_keeps_needs_attention_and_payload() {
    fault::reset();
    let (trace_fixture, trace_id) = restore_metadata_fixture("recover-metadata-trace");
    let baseline_trace_index = {
        fault::start_trace();
        let _ = trace_fixture
            .port()
            .restore(&trace_id, trace_fixture.epoch(), &CancelFlag::new());
        let trace = fault::take_trace();
        trace
            .iter()
            .position(|entry| entry.contains("restore.publish_rename.rename.after"))
            .expect("rename after point")
    };
    // Crash after rename in a fresh fixture, then trace recovery metadata points.
    let (recover_trace_fixture, recover_trace_id) =
        restore_metadata_fixture("recover-metadata-trace-2");
    fault::clear_faults();
    fault::crash_at(baseline_trace_index);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _ = recover_trace_fixture.port().restore(
            &recover_trace_id,
            recover_trace_fixture.epoch(),
            &CancelFlag::new(),
        );
    }));
    fault::clear_faults();
    fault::start_trace();
    let outcome = recover_trace_fixture
        .port()
        .recover(recover_trace_fixture.epoch());
    let recover_trace = fault::take_trace();
    assert_eq!(outcome, TrashRecoverOutcome::Recovered);
    let recovery_point_index = recover_trace
        .iter()
        .position(|entry| entry.contains("restore.metadata.xattr_set.before"))
        .expect("recovery metadata xattr point");
    let _ = recover_trace_fixture;

    for (label, suspicious) in [
        ("recovery-metadata-fail-xattr", recovery_point_index),
        (
            "recovery-metadata-fail-mode",
            recover_trace
                .iter()
                .position(|entry| entry.contains("restore.metadata.fchmod.before"))
                .expect("recovery fchmod point"),
        ),
        (
            "recovery-metadata-fail-fsync",
            recover_trace
                .iter()
                .position(|entry| entry.contains("restore.metadata.metadata_fsync.before"))
                .expect("recovery metadata fsync point"),
        ),
    ] {
        let (fixture, id) = restore_metadata_fixture(label);
        fault::clear_faults();
        fault::crash_at(baseline_trace_index);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ = fixture
                .port()
                .restore(&id, fixture.epoch(), &CancelFlag::new());
        }));
        fault::clear_faults();
        fault::fail_at(suspicious);
        let outcome = fixture.port().recover(fixture.epoch());
        fault::clear_faults();
        assert_eq!(outcome, TrashRecoverOutcome::NeedsAttention, "{label}");
        assert!(
            fixture.payload_bytes(&id).is_some(),
            "{label} keeps payload"
        );
        let journal = std::fs::read_to_string(fixture.entry_dir(&id).join("journal")).unwrap();
        assert!(!journal.contains("RestorePublished"), "{label}");
        assert!(!journal.contains("\"kind\":\"Restored\""), "{label}");
        let listed = fixture.port().list(fixture.epoch());
        match listed {
            TrashListOutcome::Listed(entries) => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].state, TrashState::NeedsAttention);
                assert!(!entries[0].can_restore && !entries[0].can_delete);
            }
            other => panic!("{label} list: {other:?}"),
        }
    }
    fault::reset();
}
