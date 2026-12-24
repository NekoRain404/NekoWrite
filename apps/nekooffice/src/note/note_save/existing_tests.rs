use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::note::note_file_lease::FileWorkerLease;
use crate::note::note_save::replace_state::{
    BoundWorkerOutcome, REPLACE_SAVE_CHANGED, REPLACE_SAVE_REPLACED_STALE,
    REPLACE_SAVE_STALE_RESULT, REPLACE_SAVE_TICKET_EXHAUSTED, REPLACE_SAVE_TOO_LARGE,
    REPLACE_SAVE_UNKNOWN,
};
use crate::note::note_save::state::{
    BOUND_SAVE_BUSY, BOUND_SAVE_NO_BASELINE, BOUND_SAVE_START_FAILED,
};
use crate::note::note_session_replace::{BoundSaveBegin, BoundSaveCaptureError};
use crate::note::note_session_save::FirstSaveStart;
use crate::note::{NoteKind, NoteSeed, NoteSession, NoteUi};
use crate::route::HOME_ROUTE_ID;
use nekooffice_docs::{SaveOutcome, SaveTargetId};
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome;
use nekooffice_platform::{
    CreatedFileBaseline, ExistingFileCheckOutcome, LinuxSelectedFilePort, SelectedFilePort,
    SelectedFileTarget, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

struct CountingExisting {
    calls: Arc<AtomicUsize>,
}

impl ExistingFileCheckPort for CountingExisting {
    fn check_existing(
        &self,
        _request: &ExistingFileCheckRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        ExistingFileCheckOutcome::Unavailable
    }
}

struct CountingSelected {
    calls: Arc<AtomicUsize>,
}

impl SelectedFilePort for CountingSelected {
    fn write_new_file(
        &self,
        _request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        SelectedFileWriteOutcome::Created
    }
}

fn real_baseline_named(tag: &str) -> CreatedFileBaseline {
    let target = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target");
    let dir = std::fs::canonicalize(target)
        .unwrap_or_else(|_| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")))
        .join("nko-app-baseline-unit");
    std::fs::create_dir_all(&dir).expect("baseline dir");
    let path = dir.join(format!("baseline-lib-{}-{tag}.md", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let request = SelectedFileWriteRequest::new(target, b"baseline".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation
        .created_baseline()
        .expect("created baseline")
        .clone();
    let _ = std::fs::remove_file(&path);
    baseline
}

fn real_baseline() -> CreatedFileBaseline {
    static BASE: std::sync::OnceLock<CreatedFileBaseline> = std::sync::OnceLock::new();
    BASE.get_or_init(|| real_baseline_named("base")).clone()
}

fn bound_tab_with_baseline(
    baseline: Option<CreatedFileBaseline>,
) -> (NoteUi, OpenId, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let selected_calls = Arc::new(AtomicUsize::new(0));
    let existing_calls = Arc::new(AtomicUsize::new(0));
    let selected: Arc<dyn SelectedFilePort> = Arc::new(CountingSelected {
        calls: Arc::clone(&selected_calls),
    });
    let existing: Arc<dyn ExistingFileCheckPort> = Arc::new(CountingExisting {
        calls: Arc::clone(&existing_calls),
    });
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        crate::note::NoteFilePorts::new(
            selected,
            existing,
            crate::startup_migration::unavailable_selected_file_read_port(),
        )
        .with_history_access(crate::note::note_save::test_ports::test_history()),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("md");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "body"))
        .expect("edit");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let target_id = SaveTargetId::new("first-save:1");
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("expected first-save ticket");
    };
    let completion = note
        .session
        .with(|session| session.complete_first_save(ticket, SaveOutcome::Saved));
    assert!(matches!(
        completion.result,
        nekooffice_docs::SaveResult::Clean | nekooffice_docs::SaveResult::StillDirty
    ));
    let target = SelectedFileTarget::new("/tmp/nko/probe.md").expect("valid target");
    assert!(
        note.session
            .with(|session| { session.record_bound_target(open, target_id, target, baseline) })
    );
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("remount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "changed"))
        .expect("edit again");
    note.sync();
    (note, open, selected_calls, existing_calls)
}

fn bound_tab_without_baseline() -> (NoteUi, OpenId, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    bound_tab_with_baseline(None)
}

#[component]
fn BaselineMissingProbe() -> impl IntoElement {
    let (note, open, selected_calls, existing_calls) = bound_tab_without_baseline();
    let reason = note.save_disabled_reason_untracked() == Some(BOUND_SAVE_NO_BASELINE);
    let label = note.save_button_label() == crate::note::SAVE_LABEL;
    note.begin_save();
    let error = note.save_error.get_untracked() == Some(BOUND_SAVE_NO_BASELINE.to_owned());
    let targetless = note.view.get_untracked().active_doc.is_some_and(|doc| {
        doc.target_bound && !doc.baseline_available && doc.dirty && !doc.reconciling
    });
    let docs_saving = note
        .session
        .with(|session| session.workspace.snapshot(open).is_some_and(|s| s.saving));
    let summary = format!(
        "{reason}|{label}|{error}|{targetless}|{docs_saving}|{}|{}",
        selected_calls.load(Ordering::SeqCst),
        existing_calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("baseline-probe")
        .title("Baseline probe")
        .content(move || text(summary.clone()).test_id("baseline-probe"))
}

#[test]
fn baseline_missing_handler_writes_error_with_zero_ticket_lease_and_port_calls()
-> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<BaselineMissingProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:baseline-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:baseline-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|false|0|0");
    Ok(())
}

#[test]
fn capture_target_id_must_match_docs_snapshot() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "body")
        .expect("edit");
    let captured = session.capture_active_save().expect("capture");
    let target_id = SaveTargetId::new("first-save:1");
    let FirstSaveStart::Started { ticket, .. } =
        session.begin_first_save(open, captured.revision, target_id.clone())
    else {
        panic!("expected started");
    };
    let completion = session.complete_first_save(ticket, SaveOutcome::Saved);
    assert!(matches!(
        completion.result,
        nekooffice_docs::SaveResult::Clean | nekooffice_docs::SaveResult::StillDirty
    ));
    let target = SelectedFileTarget::new("/tmp/nko/probe.md").expect("valid target");
    assert!(session.record_bound_target(open, target_id, target, None));
    let generation = session.mount_editor(open).expect("remount");
    session
        .edit_from_editor(open, generation, None, "changed")
        .expect("edit again");
    assert_eq!(
        session.capture_bound_save(),
        Err(BoundSaveCaptureError::NoBaseline)
    );
    session
        .tabs
        .get_mut(&open)
        .expect("tab")
        .bound_target
        .as_mut()
        .expect("bound")
        .target_id = SaveTargetId::new("other");
    assert_eq!(
        session.capture_bound_save(),
        Err(BoundSaveCaptureError::TargetMismatch)
    );
}

#[component]
fn BoundBusyProbe() -> impl IntoElement {
    let (note, open, selected_calls, existing_calls) =
        bound_tab_with_baseline(Some(real_baseline()));
    let lease = note.file_lease.get();
    let held = FileWorkerLease::acquire(Arc::clone(&lease)).expect("lease");
    let reason = note.save_disabled_reason_untracked()
        == Some(crate::note::note_save::state::SAVE_REASON_LEASE_BUSY);
    note.begin_bound_save();
    drop(held);
    let busy_error = note.save_error.get_untracked() == Some(BOUND_SAVE_BUSY.to_owned());
    let docs_saving = note
        .session
        .with(|session| session.workspace.snapshot(open).is_some_and(|s| s.saving));
    let summary = format!(
        "{reason}|{busy_error}|{docs_saving}|{}|{}",
        selected_calls.load(Ordering::SeqCst),
        existing_calls.load(Ordering::SeqCst)
    );
    nsh_core::element::desktop::window()
        .id("busy-probe")
        .title("Busy probe")
        .content(move || text(summary.clone()).test_id("busy-probe"))
}

#[test]
fn bound_save_lease_busy_writes_error_with_zero_ticket_and_zero_worker() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<BoundBusyProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:busy-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:busy-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|false|0|0");
    Ok(())
}

#[test]
fn bound_begin_refusals_map_exhaustion_and_start_failure() {
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::Refused(
            nekooffice_docs::Refusal::IdentityExhausted
        )),
        Some(REPLACE_SAVE_TICKET_EXHAUSTED)
    );
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("md");
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::Refused(
            nekooffice_docs::Refusal::NoSaveTarget(open)
        )),
        Some(BOUND_SAVE_START_FAILED)
    );
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::Blocked),
        Some(BOUND_SAVE_START_FAILED)
    );
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::NoBaseline),
        Some(BOUND_SAVE_NO_BASELINE)
    );
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::TargetMismatch),
        Some(BOUND_SAVE_START_FAILED)
    );
    assert_eq!(
        bound_begin_failure(BoundSaveBegin::TooLarge),
        Some(REPLACE_SAVE_TOO_LARGE)
    );
}

#[path = "existing_tests/outcomes.rs"]
mod outcomes;
#[path = "existing_tests/targets.rs"]
mod targets;
