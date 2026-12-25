//! Internal helper-only tests for restore boundaries that app_root cannot inject.

use std::path::PathBuf;
use std::sync::Arc;

use super::note_file_lease::lease_busy;
use super::note_save_history_policy::{
    HistoryLoadPhase, HistorySelection, HistorySourceBinding, RESTORE_BUSY, RESTORE_CREATE_FAILED,
    RestoreWorkerOutcome,
};
use super::{FirstSaveStart, NoteFilePorts, NoteKind, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::snapshot::LocaleSnapshot;
use crate::startup_migration::root_session::{HistoryAccess, UnavailableHistoryAccess};
use nekooffice_docs::{SaveOutcome, SaveTargetId};
use nekooffice_localization::MessageId;
use nekooffice_platform::save_history::{
    HistoryDocumentKey, HistoryProvenance, HistoryVersionId, HistoryVersionState,
    HistoryVersionSummary,
};
use nekooffice_platform::{
    CancelFlag, Fingerprint, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn temp_target(name: &str) -> PathBuf {
    let dir = std::env::var("CARGO_TARGET_TMPDIR")
        .or_else(|_| std::env::var("CARGO_TARGET_DIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target")
        });
    std::fs::create_dir_all(&dir).expect("test dir");
    dir.join(format!("{name}-{}.md", std::process::id()))
}

fn bound_note() -> (NoteUi, nekooffice_docs::OpenId) {
    let path = temp_target("nko-history-boundary");
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let _ = std::fs::remove_file(&path);
    let request = SelectedFileWriteRequest::new(target.clone(), b"x".to_vec(), 1).expect("req");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation.created_baseline().expect("baseline").clone();
    let _ = std::fs::remove_file(&path);

    let locale: Signal<LocaleSnapshot> = signal(LocaleSnapshot::bootstrap());
    let ports = NoteFilePorts::new(
        crate::startup_migration::unavailable_selected_file_port(),
        crate::startup_migration::unavailable_existing_file_port(),
        crate::startup_migration::unavailable_selected_file_read_port(),
    )
    .with_history_access(super::note_save::test_ports::test_history());
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        ports,
        signal(None),
        signal(HOME_ROUTE_ID),
    )
    .with_locale_snapshot(locale);
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "body"))
        .expect("edit");
    note.sync();
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let target_id = SaveTargetId::new("first-save:1");
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("expected save start");
    };
    let completion = note
        .session
        .with(|session| session.complete_first_save(ticket, SaveOutcome::Saved));
    assert!(matches!(
        completion.result,
        nekooffice_docs::SaveResult::Clean | nekooffice_docs::SaveResult::StillDirty
    ));
    assert!(note.session.with(|session| session.record_bound_target(
        open,
        target_id,
        target.clone(),
        Some(baseline.clone()),
    )));
    let _ = note.session.with(|session| session.mount_editor(open));
    note.sync();
    let summary = HistoryVersionSummary {
        document_key: HistoryDocumentKey::new("history-doc").expect("doc"),
        version_id: HistoryVersionId::new("00000000000000000001-00000000000000000000000000000000")
            .expect("version"),
        sequence: 1,
        captured_at_ms: 123,
        bytes_len: 4,
        state: HistoryVersionState::Ordinary,
        old_fingerprint: Fingerprint("old".to_owned()),
        candidate_fingerprint: Fingerprint("new".to_owned()),
        provenance: HistoryProvenance::CurrentDocument,
    };
    note.history_open.set(true);
    note.history_phase.set(HistoryLoadPhase::Ready);
    note.history_selected.set(Some(HistorySelection {
        document_key: summary.document_key.clone(),
        version_id: summary.version_id.clone(),
    }));
    note.history_versions.set(vec![summary]);
    note.history_binding.with(|slot| {
        *slot = Some(HistorySourceBinding {
            open,
            kind: NoteKind::Md,
            target,
            baseline,
        })
    });
    (note, open)
}

#[component]
fn BoundaryProbe() -> impl IntoElement {
    let (busy_note, _) = bound_note();
    let _gate = busy_note
        .history_gates
        .with(|gates| gates.try_acquire("history-doc"))
        .expect("doc gate");
    busy_note.begin_history_restore();
    let busy = busy_note.history_restore_error.get_untracked() == Some(RESTORE_BUSY)
        && !busy_note.history_restore_pending.get_untracked();
    drop(_gate);

    let (guard_note, _) = bound_note();
    let unavailable: Arc<dyn HistoryAccess> = Arc::new(UnavailableHistoryAccess);
    guard_note.history_access.with(|slot| *slot = unavailable);
    guard_note.begin_history_restore();
    let guard_unavailable = guard_note.history_restore_error.get_untracked()
        == Some(MessageId::NoteSaveHistoryUnavailable)
        && !lease_busy(&guard_note.file_lease.get());

    let (not_created, open) = bound_note();
    not_created.history_restore_pending.set(true);
    not_created.open_ticket.set(1);
    not_created.finish_history_restore_worker(
        1,
        open,
        RestoreWorkerOutcome::NotCreated {
            target_exists: false,
            cancelled: false,
            failed: true,
        },
    );
    let not_created_failed =
        not_created.history_restore_error.get_untracked() == Some(RESTORE_CREATE_FAILED);

    let (worker_error, open) = bound_note();
    worker_error.history_restore_pending.set(true);
    worker_error.open_ticket.set(1);
    worker_error.finish_history_restore_worker(
        1,
        open,
        RestoreWorkerOutcome::NotStarted {
            expired: false,
            integrity: false,
            too_large: false,
            stale: false,
            failed: true,
        },
    );
    let worker_failed =
        worker_error.history_restore_error.get_untracked() == Some(RESTORE_CREATE_FAILED);
    let summary = format!("{busy}|{guard_unavailable}|{not_created_failed}|{worker_failed}");
    nsh_core::element::desktop::window()
        .id("note-save-history-boundary-probe")
        .content(move || text(summary.clone()).test_id("note-save-history-boundary-probe"))
}

#[test]
fn helper_only_restore_busy_guard_and_worker_failures_map_exact() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<BoundaryProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:note-save-history-boundary-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:note-save-history-boundary-probe"))?
        .ok_or("missing boundary probe")?
        .name;
    assert_eq!(name, "true|true|true|true");
    Ok(())
}
