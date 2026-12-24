//! Crash and fault-injection matrix for every fsync/rename/unlink stage.

use std::panic::{AssertUnwindSafe, catch_unwind};

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::TrashState;

use super::fault;
use super::test_support::{Fixture, fixture as new_fixture};
use super::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashDeleteOutcome, TrashListOutcome,
    TrashRecoverOutcome, TrashRestoreOutcome, TrashRetireOutcome,
};

const SOURCE: &[u8] = b"hello-crash-matrix";

fn move_operation(fixture: &Fixture) -> bool {
    let target = fixture.write_file("note.md", SOURCE);
    let port = fixture.port();
    let captured = match fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => return false,
    };
    matches!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    )
}

fn move_invariant(fixture: &Fixture, context: &str) {
    let port = fixture.port();
    let _ = port.recover(fixture.epoch());
    let entries = fixture.list(port.as_ref());
    let source = fixture.source_path("note.md");
    let source_ok = std::fs::read(&source).ok().as_deref() == Some(SOURCE);
    let retired: Vec<_> = entries
        .iter()
        .filter(|entry| entry.state == TrashState::Retired)
        .collect();
    if source_ok {
        assert!(
            entries.is_empty(),
            "uncommitted source exists but trash kept entries: {entries:?}"
        );
    } else {
        assert_eq!(
            entries.len(),
            1,
            "retired move must leave exactly one entry ({context}): {entries:?}"
        );
        assert_eq!(
            retired.len(),
            1,
            "expected retired ({context}): {entries:?}"
        );
        assert_eq!(
            fixture.payload_bytes(&retired[0].id).as_deref(),
            Some(SOURCE)
        );
        assert!(retired[0].can_restore && retired[0].can_delete);
    }
}

#[test]
fn crash_and_fault_matrix_for_capture_and_retire() {
    fault::reset();
    let baseline = new_fixture("move-trace");
    fault::start_trace();
    assert!(move_operation(&baseline));
    let trace = fault::take_trace();
    assert!(trace.len() > 15, "trace too short: {trace:?}");
    for needle in [
        "payload.fsync",
        "capture.journal.initial_journal",
        "capture.publish.rename",
        "retire.intent.journal",
        "retire.quarantine.rename",
        "retire.quarantine.unlink",
        "retire.retired.journal",
    ] {
        assert!(
            trace.iter().any(|point| point.contains(needle)),
            "trace missing {needle}: {trace:?}"
        );
    }
    for index in 0..trace.len() {
        let crash_fixture = new_fixture(&format!("move-crash-{index}"));
        fault::clear_faults();
        fault::crash_at(index);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ = move_operation(&crash_fixture);
        }));
        fault::clear_faults();
        move_invariant(
            &crash_fixture,
            &format!("crash {index} {:?}", trace.get(index)),
        );

        let fail_fixture = new_fixture(&format!("move-fail-{index}"));
        fault::fail_at(index);
        let _ = move_operation(&fail_fixture);
        fault::clear_faults();
        move_invariant(
            &fail_fixture,
            &format!("fail {index} {:?}", trace.get(index)),
        );
    }
    fault::reset();
}

fn restore_setup(label: &str) -> (Fixture, String) {
    let fixture = new_fixture(label);
    let id = fixture.retire_new("docs/nested/note.md", SOURCE);
    std::fs::remove_dir_all(fixture.root_path.join("docs")).expect("remove original dirs");
    (fixture, id)
}

fn restore_invariant(fixture: &Fixture, id: &str, context: &str) {
    let port = fixture.port();
    let _ = port.recover(fixture.epoch());
    let entries = fixture.list(port.as_ref());
    let source = fixture.source_path("docs/nested/note.md");
    let source_ok = std::fs::read(&source).ok().as_deref() == Some(SOURCE);
    let payload_copies = entries
        .iter()
        .filter(|entry| fixture.payload_bytes(&entry.id).as_deref() == Some(SOURCE))
        .count();
    let copies = usize::from(source_ok) + payload_copies;
    let attention = entries
        .iter()
        .any(|entry| entry.state == TrashState::NeedsAttention);
    assert!(
        copies >= 1,
        "restore crash lost the document ({context}; entries: {entries:?}, source_ok={source_ok}, id={id})"
    );
    if !attention {
        assert_eq!(
            copies, 1,
            "restore crash duplicated or lost bytes ({context}): {entries:?}"
        );
    }
    for entry in &entries {
        if entry.state == TrashState::NeedsAttention {
            assert!(!entry.can_restore && !entry.can_delete);
        }
    }
    if let Some(parent) = source.parent()
        && let Ok(nodes) = std::fs::read_dir(parent)
    {
        for node in nodes.flatten() {
            let name = node.file_name();
            assert!(
                !name.to_string_lossy().starts_with(".nko-trash-restore-"),
                "temporary restore file leaked ({context}): {name:?}"
            );
        }
    }
}

#[test]
fn crash_and_fault_matrix_for_restore_intent_dirs_publishing_published_and_restored() {
    fault::reset();
    let (baseline, id) = restore_setup("restore-trace");
    fault::start_trace();
    let restored = baseline
        .port()
        .restore(&id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    assert_eq!(restored, TrashRestoreOutcome::Restored { entry_id: id });
    for needle in [
        "restore.intent.journal",
        "restore.dirs.journal",
        "restore.temp_fsync",
        "restore.publishing.journal",
        "restore.publish_rename.rename",
        "restore.published.journal",
        "restore.payload_unlink.unlink",
        "restore.restored.journal",
    ] {
        assert!(
            trace.iter().any(|point| point.contains(needle)),
            "restore trace missing {needle}: {trace:?}"
        );
    }
    for index in 0..trace.len() {
        let (crash_fixture, crash_id) = restore_setup(&format!("restore-crash-{index}"));
        fault::clear_faults();
        fault::crash_at(index);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ =
                crash_fixture
                    .port()
                    .restore(&crash_id, crash_fixture.epoch(), &CancelFlag::new());
        }));
        fault::clear_faults();
        restore_invariant(
            &crash_fixture,
            &crash_id,
            &format!("crash {index} {:?}", trace.get(index)),
        );

        let (fail_fixture, fail_id) = restore_setup(&format!("restore-fail-{index}"));
        fault::fail_at(index);
        let _ = fail_fixture
            .port()
            .restore(&fail_id, fail_fixture.epoch(), &CancelFlag::new());
        fault::clear_faults();
        restore_invariant(
            &fail_fixture,
            &fail_id,
            &format!("fail {index} {:?}", trace.get(index)),
        );
    }
    fault::reset();
}

fn delete_setup(label: &str) -> (Fixture, String) {
    let fixture = new_fixture(label);
    let id = fixture.retire_new("note.md", SOURCE);
    (fixture, id)
}

fn delete_invariant(fixture: &Fixture, id: &str) {
    let port = fixture.port();
    let _ = port.recover(fixture.epoch());
    let entries = fixture.list(port.as_ref());
    assert!(
        !fixture.source_path("note.md").exists(),
        "permanent delete must never recreate the source"
    );
    for entry in &entries {
        match entry.state {
            TrashState::Retired => {
                assert_eq!(fixture.payload_bytes(&entry.id).as_deref(), Some(SOURCE));
                assert!(entry.can_restore);
            }
            TrashState::NeedsAttention => {
                assert!(!entry.can_restore && !entry.can_delete);
            }
            other => panic!("unexpected delete state {other:?}"),
        }
    }
    let still_retired = entries
        .iter()
        .any(|entry| entry.id == id && entry.state == TrashState::Retired);
    let payload_exists = fixture.payload_bytes(id).is_some();
    if still_retired {
        assert!(payload_exists);
    }
    if !entries.iter().any(|entry| entry.id == id) && !payload_exists {
        // Completed deletion leaves no entry directory at all.
        assert!(!fixture.entry_dir(id).exists() || entries.iter().any(|entry| entry.id == id));
    }
}

#[test]
fn crash_and_fault_matrix_for_delete_intent_and_deleted() {
    fault::reset();
    let (baseline, id) = delete_setup("delete-trace");
    fault::start_trace();
    let deleted = baseline
        .port()
        .delete_permanently(&id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    assert_eq!(deleted, TrashDeleteOutcome::Deleted { entry_id: id });
    for needle in [
        "delete.intent.journal",
        "delete.payload.unlink",
        "delete.deleted.journal",
        "delete.cleanup.rmdir",
    ] {
        assert!(
            trace.iter().any(|point| point.contains(needle)),
            "delete trace missing {needle}: {trace:?}"
        );
    }
    for index in 0..trace.len() {
        let (crash_fixture, crash_id) = delete_setup(&format!("delete-crash-{index}"));
        fault::clear_faults();
        fault::crash_at(index);
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let _ = crash_fixture.port().delete_permanently(
                &crash_id,
                crash_fixture.epoch(),
                &CancelFlag::new(),
            );
        }));
        fault::clear_faults();
        delete_invariant(&crash_fixture, &crash_id);

        let (fail_fixture, fail_id) = delete_setup(&format!("delete-fail-{index}"));
        fault::fail_at(index);
        let _ = fail_fixture.port().delete_permanently(
            &fail_id,
            fail_fixture.epoch(),
            &CancelFlag::new(),
        );
        fault::clear_faults();
        delete_invariant(&fail_fixture, &fail_id);
    }
    fault::reset();
}

#[test]
fn durable_delete_intent_cannot_be_cancelled_and_recovery_completes_delete() {
    fault::reset();
    let (baseline, id) = delete_setup("delete-intent-trace");
    fault::start_trace();
    let _ = baseline
        .port()
        .delete_permanently(&id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    let index = trace
        .iter()
        .position(|point| point.contains("delete.intent.journal.dir_fsync.after"))
        .expect("delete intent dir fsync point");

    let (fixture, id) = delete_setup("delete-intent-crash");
    fault::clear_faults();
    fault::crash_at(index);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _ = fixture
            .port()
            .delete_permanently(&id, fixture.epoch(), &CancelFlag::new());
    }));
    fault::clear_faults();
    let port = fixture.port();
    assert_eq!(
        port.recover(fixture.epoch()),
        TrashRecoverOutcome::Recovered
    );
    let entries = fixture.list(port.as_ref());
    assert!(
        entries.is_empty(),
        "recovery must finish the committed delete: {entries:?}"
    );
    assert_eq!(fixture.payload_bytes(&id), None);
    assert_eq!(
        port.restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Refused(super::TrashRefusal::NotFound)
    );
    fault::reset();
}

#[test]
fn terminal_entry_cleanup_failure_keeps_a_visible_needs_attention_entry() {
    fault::reset();
    let (baseline, baseline_id) = restore_setup("cleanup-trace");
    assert_eq!(
        baseline
            .port()
            .restore(&baseline_id, baseline.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Restored {
            entry_id: baseline_id.clone()
        }
    );
    fault::start_trace();
    let entries = baseline.list(baseline.port().as_ref());
    let trace = fault::take_trace();
    assert!(entries.is_empty());
    let index = trace
        .iter()
        .position(|point| point.contains("recover.cleanup.rmdir.before"))
        .expect("cleanup rmdir point in trace");

    let (fixture, id) = restore_setup("cleanup-failure");
    assert_eq!(
        fixture
            .port()
            .restore(&id, fixture.epoch(), &CancelFlag::new()),
        TrashRestoreOutcome::Restored {
            entry_id: id.clone()
        }
    );
    fault::clear_faults();
    fault::fail_at(index);
    let outcome = fixture.port().recover(fixture.epoch());
    fault::clear_faults();
    assert!(matches!(outcome, TrashRecoverOutcome::Refused(_)));
    let entries = fixture.list(fixture.port().as_ref());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, id);
    assert_eq!(entries[0].state, TrashState::NeedsAttention);
    assert!(!entries[0].can_restore && !entries[0].can_delete);
    assert!(fixture.entry_dir(&id).exists());
    fault::reset();
}

#[test]
fn recovery_is_idempotent_on_a_needs_attention_entry() {
    use nekooffice_storage::trash::{TrashRecord, decode_journal, encode_next};

    fault::reset();
    let fixture = new_fixture("attention-idempotent");
    let id = fixture.retire_new("note.md", SOURCE);
    let entry = fixture.entry_dir(&id);
    let journal_path = entry.join("journal");
    let bytes = std::fs::read(&journal_path).unwrap();
    let view = decode_journal(&bytes).expect("journal");
    let seq = bytes.iter().filter(|byte| **byte == b'\n').count() as u64;
    let line = encode_next(
        &view,
        seq,
        &TrashRecord::NeedsAttention {
            reason: "needs review".to_owned(),
        },
    )
    .expect("attention line");
    let mut journal = std::fs::OpenOptions::new()
        .append(true)
        .open(&journal_path)
        .unwrap();
    std::io::Write::write_all(&mut journal, line.as_bytes()).unwrap();
    let port = fixture.port();
    let _ = port.recover(fixture.epoch());
    let first = fixture.list(port.as_ref());
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].state, TrashState::NeedsAttention);
    assert!(!first[0].can_restore && !first[0].can_delete);
    let again = fixture.list(port.as_ref());
    assert_eq!(again, first);
    assert_eq!(
        fixture.payload_bytes(&id).as_deref(),
        Some(SOURCE),
        "attention entry payload must stay untouched"
    );
    assert!(matches!(
        port.list(fixture.epoch()),
        TrashListOutcome::Listed(_)
    ));
    fault::reset();
}

#[test]
fn capture_unknown_retains_generated_identity_and_recovery_cleans_uncommitted() {
    fault::reset();
    let trace_fixture = new_fixture("capture-unknown-trace");
    let target = trace_fixture.write_file("note.md", SOURCE);
    let port = trace_fixture.port();
    fault::start_trace();
    let captured = match trace_fixture.capture(port.as_ref(), target) {
        TrashCaptureOutcome::Captured(captured) => captured,
        _ => panic!("capture"),
    };
    drop(captured);
    let trace = fault::take_trace();
    let index = trace
        .iter()
        .position(|point| point.contains("entries.fsync.before"))
        .expect("entries fsync point");

    let fixture = new_fixture("capture-unknown-identity");
    let target = fixture.write_file("note.md", SOURCE);
    let port = fixture.port();
    fault::fail_at(index);
    let outcome = port.capture(
        TrashCaptureRequest {
            root_epoch: fixture.epoch(),
            target: target.clone(),
            document_id: Some("doc-identity".to_owned()),
        },
        &CancelFlag::new(),
    );
    fault::clear_faults();
    let unknown = match outcome {
        TrashCaptureOutcome::Unknown(unknown) => unknown,
        other => panic!("expected capture unknown, got {other:?}"),
    };
    assert_eq!(unknown.target, target);
    assert_eq!(unknown.source.size, SOURCE.len() as u64);
    assert_eq!(unknown.source.mode, 0o600);
    assert!(!unknown.entry_id.is_empty());
    assert!(
        fixture
            .entry_dir(&unknown.entry_id)
            .join("journal")
            .exists()
    );
    assert_eq!(
        fixture.payload_bytes(&unknown.entry_id).as_deref(),
        Some(SOURCE)
    );

    let port = fixture.port();
    assert_eq!(
        port.recover(fixture.epoch()),
        TrashRecoverOutcome::Recovered
    );
    assert!(fixture.list(port.as_ref()).is_empty());
    assert_eq!(
        std::fs::read(fixture.source_path("note.md")).unwrap(),
        SOURCE
    );
    fault::reset();
}

fn crashed_restore_intent(intent_crash: usize, label: &str) -> (Fixture, String) {
    let (fixture, id) = restore_setup(label);
    fault::clear_faults();
    fault::crash_at(intent_crash);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _ = fixture
            .port()
            .restore(&id, fixture.epoch(), &CancelFlag::new());
    }));
    fault::clear_faults();
    (fixture, id)
}

#[test]
fn attention_append_failure_is_an_explicit_recovery_and_list_error() {
    fault::reset();
    let (baseline, baseline_id) = restore_setup("attention-restore-trace");
    fault::start_trace();
    let _ = baseline
        .port()
        .restore(&baseline_id, baseline.epoch(), &CancelFlag::new());
    let restore_trace = fault::take_trace();
    let intent_crash = restore_trace
        .iter()
        .position(|point| point.contains("restore.intent.journal.dir_fsync.after"))
        .expect("restore intent dir fsync point");

    let (trace_fixture, _) = crashed_restore_intent(intent_crash, "attention-recover-trace");
    fault::start_trace();
    let outcome = trace_fixture.port().recover(trace_fixture.epoch());
    let recover_trace = fault::take_trace();
    assert_eq!(outcome, TrashRecoverOutcome::NeedsAttention);
    let attention_index = recover_trace
        .iter()
        .position(|point| point.contains("recover.attention"))
        .expect("attention append point in recovery trace");

    let (fixture, _) = crashed_restore_intent(intent_crash, "attention-write-failure");
    fault::fail_at(attention_index);
    let outcome = fixture.port().recover(fixture.epoch());
    fault::clear_faults();
    assert!(
        matches!(outcome, TrashRecoverOutcome::Refused(_)),
        "attention write failure must surface as explicit recovery error: {outcome:?}"
    );

    fault::fail_at(attention_index);
    let listed = fixture.port().list(fixture.epoch());
    fault::clear_faults();
    assert!(
        matches!(listed, TrashListOutcome::Refused(_)),
        "nonlistable entry with failed attention append must not be hidden: {listed:?}"
    );

    let listed = fixture.port().list(fixture.epoch());
    match listed {
        TrashListOutcome::Listed(entries) => {
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].state, TrashState::NeedsAttention);
            assert!(!entries[0].can_restore && !entries[0].can_delete);
            assert!(entries[0].attention.is_some());
        }
        other => panic!("list after successful attention append: {other:?}"),
    }
    fault::reset();
}

#[test]
fn restore_temp_private_mode_is_strict_and_unverified_temp_is_kept_for_attention() {
    use std::os::unix::fs::PermissionsExt;

    fault::reset();
    let (baseline, baseline_id) = restore_setup("temp-private-trace");
    fault::start_trace();
    let _ = baseline
        .port()
        .restore(&baseline_id, baseline.epoch(), &CancelFlag::new());
    let trace = fault::take_trace();
    let create_crash = trace
        .iter()
        .position(|point| point.contains("restore.temp.create.after"))
        .expect("restore temp create point");

    let (fixture, id) = restore_setup("temp-private-mode");
    fault::clear_faults();
    fault::crash_at(create_crash);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _ = fixture
            .port()
            .restore(&id, fixture.epoch(), &CancelFlag::new());
    }));
    fault::clear_faults();
    let parent = fixture.source_path("docs/nested");
    let temp = std::fs::read_dir(&parent)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".nko-trash-restore-"))
        })
        .expect("restore temp file after crash");
    std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o644)).unwrap();

    let outcome = fixture.port().recover(fixture.epoch());
    assert_eq!(outcome, TrashRecoverOutcome::NeedsAttention);
    assert!(temp.exists(), "unverified temp must remain untouched");
    let entries = fixture.list(fixture.port().as_ref());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].state, TrashState::NeedsAttention);
    assert!(!entries[0].can_restore && !entries[0].can_delete);
    assert_eq!(std::fs::read(&temp).unwrap(), b"");
    fault::reset();
}
