use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::note::note_file_lease::FileWorkerLease;
use crate::note::note_save::replace_state::{
    BoundWorkerOutcome, REPLACE_SAVE_CHANGED, REPLACE_SAVE_STALE_RESULT,
    REPLACE_SAVE_TICKET_EXHAUSTED, REPLACE_SAVE_TOO_LARGE, REPLACE_SAVE_UNKNOWN,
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
        ),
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

fn checking_bound_setup() -> (NoteUi, OpenId, BoundSaveContext, u64) {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let capture = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    let BoundSaveBegin::Started(ticket) = note
        .session
        .with(|session| session.begin_bound_save(&capture))
    else {
        panic!("expected bound ticket");
    };
    let attempt = ticket.number;
    let context = BoundSaveContext {
        open,
        target_id: capture.target_id.clone(),
        target: capture.target.clone(),
        baseline: capture.baseline.clone(),
        docs_ticket: ticket,
        attempt,
    };
    note.save_ticket.set(Some(attempt));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.bound_save_context
        .with(|slot| *slot = Some(context.clone()));
    (note, open, context, attempt)
}

#[component]
fn BoundStaleTargetProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.session.with(|session| {
        session
            .tabs
            .get_mut(&open)
            .expect("tab")
            .bound_target
            .as_mut()
            .expect("bound")
            .target_id = SaveTargetId::new("stale-target");
    });
    let new_baseline = real_baseline_named("should-not-apply");
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Replaced {
                baseline: new_baseline.clone(),
            }),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let view = note.view.get_untracked().active_doc.expect("active");
    let summary = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        note.save_error.get_untracked().as_deref() == Some(REPLACE_SAVE_STALE_RESULT),
        note.save_status.get_untracked().is_none(),
        note.save_phase.get_untracked() == SavePhase::Result,
        !snap.reconciling
            && !snap.saving
            && snap.dirty
            && snap.target == Some(context.target_id.clone()),
        bound.as_ref().is_some_and(|b| {
            b.target == context.target
                && b.baseline.as_ref() == Some(&context.baseline)
                && b.baseline.as_ref() != Some(&new_baseline)
        }),
        view.target_bound && !view.reconciling,
        note.save_ticket.get_untracked().is_none()
            && note.bound_save_context.with(|slot| slot.is_none()),
        !note.file_lease.with(|lease| lease.load(Ordering::SeqCst))
    );
    nsh_core::element::desktop::window()
        .id("stale-target-probe")
        .title("Stale target probe")
        .content(move || text(summary.clone()).test_id("stale-target-probe"))
}

#[component]
fn BoundStaleBaselineProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.session.with(|session| {
        session
            .tabs
            .get_mut(&open)
            .expect("tab")
            .bound_target
            .as_mut()
            .expect("bound")
            .baseline = None;
    });
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let view = note.view.get_untracked().active_doc.expect("active");
    let summary = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        note.save_error.get_untracked().as_deref() == Some(REPLACE_SAVE_STALE_RESULT),
        note.save_status.get_untracked().is_none(),
        !snap.reconciling
            && !snap.saving
            && snap.dirty
            && snap.target == Some(context.target_id.clone()),
        bound
            .as_ref()
            .is_some_and(|b| b.target == context.target && b.baseline.is_none()),
        view.target_bound && !view.reconciling && !view.baseline_available,
        note.save_ticket.get_untracked().is_none()
            && note.bound_save_context.with(|slot| slot.is_none()),
        !note.file_lease.with(|lease| lease.load(Ordering::SeqCst)),
        note.save_phase.get_untracked() == SavePhase::Result
    );
    nsh_core::element::desktop::window()
        .id("stale-baseline-probe")
        .title("Stale baseline probe")
        .content(move || text(summary.clone()).test_id("stale-baseline-probe"))
}

#[component]
fn BoundStaleTicketProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let ignored = note.save_phase.get_untracked() == SavePhase::WorkerRunning
        && note.save_ticket.get_untracked() == Some(attempt)
        && note.save_error.get_untracked().is_none()
        && note
            .session
            .with(|session| session.workspace.snapshot(open))
            .is_some_and(|snap| {
                snap.saving && !snap.reconciling && snap.target == Some(context.target_id.clone())
            })
        && note.bound_save_context.with(|slot| slot.is_some());
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let settled = note.save_error.get_untracked().as_deref() == Some(REPLACE_SAVE_CHANGED)
        && note.save_phase.get_untracked() == SavePhase::Result
        && note
            .session
            .with(|session| session.workspace.snapshot(open))
            .is_some_and(|snap| {
                !snap.saving
                    && !snap.reconciling
                    && snap.dirty
                    && snap.target == Some(context.target_id.clone())
            });
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Preflight(ExistingFileCheckOutcome::Changed),
        )),
    );
    let old_ignored_after_result = note.save_error.get_untracked().as_deref()
        == Some(REPLACE_SAVE_CHANGED)
        && note.save_phase.get_untracked() == SavePhase::Result
        && note
            .session
            .with(|session| {
                session
                    .tabs
                    .get(&open)
                    .and_then(|tab| tab.bound_target.clone())
            })
            .is_some_and(|bound| bound.target == context.target && bound.baseline.is_some());
    let summary = format!("{ignored}|{settled}|{old_ignored_after_result}");
    nsh_core::element::desktop::window()
        .id("stale-ticket-probe")
        .title("Stale ticket probe")
        .content(move || text(summary.clone()).test_id("stale-ticket-probe"))
}

#[component]
fn BoundUnknownLateProbe() -> impl IntoElement {
    let (note, open, context, attempt) = checking_bound_setup();
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Unknown),
        )),
    );
    let unknown_settled = note.save_error.get_untracked().as_deref() == Some(REPLACE_SAVE_UNKNOWN)
        && note.save_phase.get_untracked() == SavePhase::Result;
    note.finish_bound_save_worker(
        attempt,
        Ok((
            attempt,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    note.finish_bound_save_worker(
        attempt + 1,
        Ok((
            attempt + 1,
            BoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    let snap = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let bound = note.session.with(|session| {
        session
            .tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.clone())
    });
    let late_ignored = note.save_error.get_untracked().as_deref() == Some(REPLACE_SAVE_UNKNOWN)
        && note.save_status.get_untracked().is_none()
        && note.save_phase.get_untracked() == SavePhase::Result
        && snap.reconciling
        && !snap.saving
        && snap.target == Some(context.target_id.clone())
        && bound.as_ref().is_some_and(|b| {
            b.target == context.target && b.baseline.as_ref() == Some(&context.baseline)
        })
        && note.save_ticket.get_untracked().is_none()
        && note.bound_save_context.with(|slot| slot.is_none())
        && !note.file_lease.with(|lease| lease.load(Ordering::SeqCst));
    let summary = format!("{unknown_settled}|{late_ignored}");
    nsh_core::element::desktop::window()
        .id("unknown-late-probe")
        .title("Unknown late probe")
        .content(move || text(summary.clone()).test_id("unknown-late-probe"))
}

#[component]
fn OwnerMismatchProbe() -> impl IntoElement {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let captured = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    let snapshot = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let captured_matches = captured.owner == snapshot.owner
        && captured.revision == snapshot.revision
        && captured.bytes == b"changed"
        && captured.target.as_os_str() == std::ffi::OsStr::new("/tmp/nko/probe.md")
        && captured.baseline == real_baseline();
    let debug = format!("{captured:?}");
    let debug_redacted = !debug.contains("changed") && debug.contains("bytes_len: 7");

    let mut other = NoteSession::new(NoteSeed::default());
    let other_open = other.new_note(NoteKind::Md).expect("other note");
    let other_capture = other.capture_active_save().expect("other capture");
    let other_owner = match other.begin_first_save(
        other_open,
        other_capture.revision,
        SaveTargetId::new("owner:other"),
    ) {
        FirstSaveStart::Started {
            ticket: other_ticket,
            ..
        } => {
            let _ = other.complete_first_save(other_ticket, SaveOutcome::Saved);
            other
                .workspace
                .advance_owner_generation(other_open)
                .expect("advance owner")
        }
        _ => panic!("expected other first-save ticket"),
    };
    let mut wrong = captured.clone();
    wrong.owner = other_owner;
    let wrong_rejected = other_owner != captured.owner
        && note
            .session
            .with(|session| session.begin_bound_save(&wrong))
            == BoundSaveBegin::Blocked;
    let snap_after = note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot");
    let wrong_zero_ticket = !snap_after.saving && snap_after.owner == captured.owner;
    let started_match = match note
        .session
        .with(|session| session.begin_bound_save(&captured))
    {
        BoundSaveBegin::Started(ticket) => {
            let matched = ticket.number > 0
                && ticket.owner == captured.owner
                && ticket.revision == captured.revision
                && ticket.target == captured.target_id;
            let _ = note
                .session
                .with(|session| session.complete_bound_save(ticket, SaveOutcome::Failed));
            matched
        }
        _ => false,
    };
    let summary = format!(
        "{captured_matches}|{debug_redacted}|{wrong_rejected}|{wrong_zero_ticket}|{started_match}"
    );
    nsh_core::element::desktop::window()
        .id("owner-mismatch-probe")
        .title("Owner mismatch probe")
        .content(move || text(summary.clone()).test_id("owner-mismatch-probe"))
}

#[component]
fn OversizedBoundProbe() -> impl IntoElement {
    let (note, open, _, _) = bound_tab_with_baseline(Some(real_baseline()));
    let mut oversized = note
        .session
        .with(|session| session.capture_bound_save())
        .expect("capture");
    oversized.bytes = vec![b'a'; 8_388_609];
    let begin_too_large = note
        .session
        .with(|session| session.begin_bound_save(&oversized))
        == BoundSaveBegin::TooLarge;
    let no_ticket = !note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot")
        .saving;
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    let huge = "a".repeat(8_388_609);
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, &huge))
        .expect("edit huge");
    let capture_too_large = note.session.with(|session| session.capture_bound_save())
        == Err(BoundSaveCaptureError::TooLarge);
    let capture_no_ticket = !note
        .session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot")
        .saving;
    let summary = format!("{begin_too_large}|{no_ticket}|{capture_too_large}|{capture_no_ticket}");
    nsh_core::element::desktop::window()
        .id("oversized-bound-probe")
        .title("Oversized bound probe")
        .content(move || text(summary.clone()).test_id("oversized-bound-probe"))
}

fn probe_app(probe: fn() -> nsh_core::element::Root, selector: &str) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(probe())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for(selector)?;
    Ok(app)
}

#[test]
fn stale_target_id_or_baseline_fails_closed_without_success_or_lock() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundStaleTargetProbe>, "id:stale-target-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-target-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true|true|true|true");
    let app = probe_app(
        Root::of::<BoundStaleBaselineProbe>,
        "id:stale-baseline-probe",
    )?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-baseline-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true|true|true|true");
    Ok(())
}

#[test]
fn stale_ticket_ignored_while_checking_and_after_completion() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundStaleTicketProbe>, "id:stale-ticket-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-ticket-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true");
    Ok(())
}

#[test]
fn owner_mismatch_fails_before_ticket_and_capture_debug_redacts_body() -> Result<(), String> {
    let app = probe_app(Root::of::<OwnerMismatchProbe>, "id:owner-mismatch-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:owner-mismatch-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true|true");
    Ok(())
}

#[test]
fn oversized_bound_capture_and_begin_fail_before_ticket() -> Result<(), String> {
    let app = probe_app(Root::of::<OversizedBoundProbe>, "id:oversized-bound-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:oversized-bound-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true|true|true");
    Ok(())
}

#[test]
fn unknown_late_callbacks_do_not_unlock_or_reapply() -> Result<(), String> {
    let app = probe_app(Root::of::<BoundUnknownLateProbe>, "id:unknown-late-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:unknown-late-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "true|true");
    Ok(())
}
