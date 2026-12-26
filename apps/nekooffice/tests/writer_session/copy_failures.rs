use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use nekooffice_docs::{OpenId, WriterFormat};
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    SelectedFileTargetError, SelectedFileWriteOutcome, SelectedFileWriteRequestError,
};
use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterPreview};

use crate::note::writer_copy::{
    WriterCopyFeedback, WriterCopyPhase, writer_copy_bytes_within_limit,
    writer_copy_capture_feedback, writer_copy_dialog, writer_copy_request_error,
    writer_copy_target_error, writer_copy_worker_feedback,
};
use crate::note::writer_open::OpenedWriter;
use crate::note::writer_session::WriterCopyCaptureError;
use crate::note::{CloseBlocked, NoteUi, TabKind};

use super::support::*;

fn note_with_writer(port: Arc<dyn nekooffice_platform::SelectedFilePort>) -> (NoteUi, OpenId) {
    let note = make_note(ports_with_selected(port, Arc::new(WordcraftCodec)), 0);
    let open = note
        .session
        .with(|session| {
            session.open_writer_preview(OpenedWriter {
                title: "source.docx".to_owned(),
                leaf: "source.docx".to_owned(),
                format: DocFileFormat::Docx,
                preview: WriterPreview {
                    text: "preview".to_owned(),
                    truncated: false,
                },
                original: Arc::from(b"original-source".as_slice()),
            })
        })
        .expect("open writer");
    note.sync();
    (note, open)
}

fn open_docx(app: &mut nsh_testing::Headless, name: &str, bytes: &[u8]) -> Result<(), String> {
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked(name, bytes)])?;
    app.wait_for("id:writer-preview-panel")?;
    Ok(())
}

#[test]
fn writer_copy_every_error_variant_maps_to_exactly_one_feedback() {
    for (error, expected) in [
        (
            SelectedFileTargetError::UnsupportedExtension,
            MessageId::WriterCopyWrongType,
        ),
        (
            SelectedFileTargetError::Empty,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::NulByte,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::Relative,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::RootPath,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::TrailingSeparator,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::EmptySegment,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::CurrentDirectory,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::ParentDirectory,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::LeafTooLong,
            MessageId::WriterCopyNotStarted,
        ),
        (
            SelectedFileTargetError::InvalidLeafEncoding,
            MessageId::WriterCopyNotStarted,
        ),
    ] {
        assert_eq!(writer_copy_target_error(error), expected, "{error:?}");
    }
    for error in [
        SelectedFileWriteRequestError::BytesTooLong,
        SelectedFileWriteRequestError::ZeroAttempt,
    ] {
        assert_eq!(
            writer_copy_request_error(error),
            WriterCopyFeedback::Error(MessageId::WriterCopyNotStarted)
        );
    }
    for error in [
        WriterCopyCaptureError::NoActiveWriter,
        WriterCopyCaptureError::TabChanged,
        WriterCopyCaptureError::TooLarge,
    ] {
        assert_eq!(
            writer_copy_capture_feedback(error),
            Some(WriterCopyFeedback::Error(MessageId::WriterCopyNotStarted))
        );
    }

    let created = real_created(DocFileFormat::Docx);
    assert_eq!(
        writer_copy_worker_feedback(7, Ok((7, created.clone()))),
        WriterCopyFeedback::Status(MessageId::WriterCopySaved)
    );
    assert_eq!(
        writer_copy_worker_feedback(
            7,
            Ok((7, not_created(SelectedFileWriteOutcome::TargetExists)))
        ),
        WriterCopyFeedback::Error(MessageId::WriterCopyExists)
    );
    assert_eq!(
        writer_copy_worker_feedback(7, Ok((7, not_created(SelectedFileWriteOutcome::Cancelled)))),
        WriterCopyFeedback::Status(MessageId::WriterCopyCancelled)
    );
    for outcome in [
        SelectedFileWriteOutcome::Unconfirmed,
        SelectedFileWriteOutcome::Created,
    ] {
        assert_eq!(
            writer_copy_worker_feedback(7, Ok((7, not_created(outcome)))),
            WriterCopyFeedback::Error(MessageId::WriterCopyUnknown)
        );
    }
    for outcome in [
        SelectedFileWriteOutcome::TargetConflict,
        SelectedFileWriteOutcome::Failed,
        SelectedFileWriteOutcome::ParentMissing,
        SelectedFileWriteOutcome::ParentNotDirectory,
        SelectedFileWriteOutcome::UnsafePath,
        SelectedFileWriteOutcome::PermissionDenied,
        SelectedFileWriteOutcome::Unsupported,
        SelectedFileWriteOutcome::Unavailable,
    ] {
        assert_eq!(
            writer_copy_worker_feedback(7, Ok((7, not_created(outcome)))),
            WriterCopyFeedback::Error(MessageId::WriterCopyNotCreated),
            "{outcome:?}"
        );
    }
    assert_eq!(
        writer_copy_worker_feedback(7, Ok((8, created))),
        WriterCopyFeedback::Error(MessageId::WriterCopyUnknown)
    );
    assert_eq!(
        writer_copy_worker_feedback(7, Err(())),
        WriterCopyFeedback::Error(MessageId::WriterCopyUnknown)
    );

    let docx = writer_copy_dialog(DocFileFormat::Docx, "Report.DOCX");
    assert_eq!(docx.title.as_deref(), Some("Save a copy"));
    assert_eq!(docx.button_label.as_deref(), Some("Save a copy"));
    assert_eq!(docx.file_name.as_deref(), Some("Report.DOCX"));
    assert_eq!(docx.filters[0].name, "DOCX");
    assert_eq!(docx.filters[0].extensions, vec!["docx"]);
    let odt = writer_copy_dialog(DocFileFormat::Odt, "Chapter.ODT");
    assert_eq!(odt.file_name.as_deref(), Some("Chapter.ODT"));
    assert_eq!(odt.filters[0].name, "ODT");
    assert_eq!(odt.filters[0].extensions, vec!["odt"]);
    assert!(writer_copy_bytes_within_limit(&vec![0u8; 8_388_608]));
    assert!(!writer_copy_bytes_within_limit(&vec![0u8; 8_388_609]));
}

#[test]
fn writer_copy_maps_worker_outcomes_and_panics_without_second_write() -> Result<(), String> {
    let dir = TempDir::new("copy-outcomes")?;
    let target = dir.file("copy.docx");
    let steps = vec![
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::TargetExists)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::TargetConflict)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::Failed)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::ParentMissing)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::ParentNotDirectory)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::UnsafePath)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::PermissionDenied)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::Unsupported)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::Unavailable)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::Unconfirmed)),
        WriteStep::Creation(not_created(SelectedFileWriteOutcome::Cancelled)),
        WriteStep::Panic,
    ];
    let port = ScriptedFilePort::new(steps);
    let mut app = start_writer_app(
        ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
        |note| note,
    )?;
    open_docx(&mut app, "source.docx", &docx_with_text("body"))?;
    let expected = [
        (
            "err",
            "The selected file already exists; nothing was overwritten.",
        ),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        ("err", "The copy could not be created; no file was written."),
        (
            "err",
            "The copy result could not be confirmed; the selected file may or may not exist. Check it before retrying.",
        ),
        ("status", "Save a copy cancelled; no file was written."),
        (
            "err",
            "The copy result could not be confirmed; the selected file may or may not exist. Check it before retrying.",
        ),
    ];
    for (index, (channel, message)) in expected.into_iter().enumerate() {
        app.on_pick_save_path(Some(target.clone()))?;
        app.press("id:writer-copy")?;
        let selector = if channel == "status" {
            "id:writer-copy-status"
        } else {
            "id:writer-copy-error"
        };
        wait_text(&mut app, selector, message)?;
        assert_eq!(port.calls().len(), index + 1);
        assert!(!target.exists());
    }
    Ok(())
}

#[test]
fn writer_copy_unknown_stale_and_cancel_flag_no_retry() -> Result<(), String> {
    run_in_engine(|| {
        let dir = TempDir::new("copy-stale").expect("dir");
        let port = ScriptedFilePort::new(Vec::new());
        let (note, _open) = note_with_writer(port.clone());
        // A blocked shared guard disables the button and makes begin a silent
        // no-op: no feedback, ticket, dialog or port call.
        let before_ticket = note.open_ticket.get_untracked();
        let lease_guard = note.file_lease.get();
        lease_guard.store(true, Ordering::SeqCst);
        assert!(!note.writer_copy_available_untracked());
        note.begin_writer_copy();
        assert_eq!(note.open_ticket.get_untracked(), before_ticket);
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::Idle);
        assert_eq!(note.writer_copy_status_id(), None);
        assert_eq!(note.writer_copy_error_id(), None);
        assert!(port.calls().is_empty());
        lease_guard.store(false, Ordering::SeqCst);
        assert!(note.writer_copy_available_untracked());
        let captured = note
            .session
            .with(|session| session.capture_active_writer_copy())
            .expect("capture");
        note.open_ticket.set(7);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(7, captured.clone());
        ui.phase.set(WriterCopyPhase::WorkerRunning);
        note.finish_writer_copy_worker(7, Ok((8, not_created(SelectedFileWriteOutcome::Failed))));
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyUnknown)
        );
        assert!(port.calls().is_empty());

        note.open_ticket.set(8);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.clear_result();
        ui.start_dialog(8, captured);
        ui.phase.set(WriterCopyPhase::WorkerRunning);
        let note_tab = note
            .session
            .with(|session| session.new_note(crate::note::NoteKind::Md))
            .expect("note");
        note.sync();
        assert!(
            note.view
                .get_untracked()
                .tabs
                .iter()
                .any(|tab| tab.kind == TabKind::Writer)
        );
        note.finish_writer_copy_worker(8, Ok((8, real_created(DocFileFormat::Docx))));
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyStale)
        );
        assert!(port.calls().is_empty());
        let active = note.session.with(|session| session.active());
        assert_eq!(active, nekooffice_docs::ActiveView::Document(note_tab));
        let _ = dir;
        Ok(())
    })
}

#[test]
fn writer_copy_close_guard_and_lease_busy_are_blocked_without_writes() -> Result<(), String> {
    run_in_engine(|| {
        let dir = TempDir::new("copy-guards").expect("dir");
        let target: PathBuf = dir.file("out.docx");
        let port = ScriptedFilePort::new(Vec::new());
        let (note, _open) = note_with_writer(port.clone());
        let captured = note
            .session
            .with(|session| session.capture_active_writer_copy())
            .expect("capture");

        note.open_ticket.set(9);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(9, captured.clone());
        assert!(note.save_close_blocked());
        assert_eq!(
            note.close_blocked.get_untracked(),
            Some(CloseBlocked::SaveInFlight)
        );
        assert!(note.writer_copy.with(|ui| {
            ui.context
                .with(|slot| slot.as_ref().is_some_and(|context| context.invalidated))
        }));
        note.finish_writer_copy_dialog(9, Ok(Some(target.clone())));
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyNotStarted)
        );
        assert_eq!(note.close_blocked.get_untracked(), None);

        note.open_ticket.set(10);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(10, captured.clone());
        ui.phase.set(WriterCopyPhase::WorkerRunning);
        assert!(note.save_pending_untracked());
        assert!(note.save_disabled_reason_untracked().is_some());
        assert!(note.save_close_blocked());
        assert!(note.writer_copy.with(|ui| {
            ui.context
                .with(|slot| slot.as_ref().is_some_and(|context| !context.invalidated))
        }));
        note.finish_writer_copy_worker(
            10,
            Ok((10, not_created(SelectedFileWriteOutcome::Unconfirmed))),
        );
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyUnknown)
        );
        assert_eq!(note.close_blocked.get_untracked(), None);
        assert!(!note.save_pending_untracked());

        note.open_ticket.set(11);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(11, captured);
        let lease = note.file_lease.get();
        lease.store(true, Ordering::SeqCst);
        note.finish_writer_copy_dialog(11, Ok(Some(target.clone())));
        lease.store(false, Ordering::SeqCst);
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyBlocked)
        );
        assert!(port.calls().is_empty());
        assert!(!target.exists());
        Ok(())
    })
}

#[test]
fn writer_copy_success_keeps_tab_clean_without_target_or_revision() -> Result<(), String> {
    run_in_engine(|| {
        let port = ScriptedFilePort::new(Vec::new());
        let (note, open) = note_with_writer(port);
        let captured = note
            .session
            .with(|session| session.capture_active_writer_copy())
            .expect("capture");
        note.open_ticket.set(1);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(1, captured);
        ui.phase.set(WriterCopyPhase::WorkerRunning);
        note.finish_writer_copy_worker(1, Ok((1, real_created(DocFileFormat::Docx))));
        assert_eq!(
            note.writer_copy_status_id(),
            Some(MessageId::WriterCopySaved)
        );
        assert_eq!(note.writer_copy_error_id(), None);
        let snapshot = note
            .session
            .with(|session| session.workspace.snapshot(open))
            .expect("snapshot");
        assert_eq!(snapshot.format, WriterFormat::Doc);
        assert_eq!(snapshot.revision.get(), 0);
        assert!(!snapshot.dirty);
        assert!(snapshot.target.is_none());
        let active = note
            .session
            .with(|session| session.view().active_writer.expect("active writer"));
        assert_eq!(active.open, open);
        assert_eq!(active.preview, "preview");
        assert_eq!(active.source_bytes_len, b"original-source".len());
        assert!(
            note.session
                .with(|session| !session.writer_tabs[&open].original.is_empty())
        );
        Ok(())
    })
}

#[test]
fn writer_copy_fake_enospc_full_disk_maps_to_not_created_and_real_adapter_unverified()
-> Result<(), String> {
    // A real ENOSPC/full-disk condition cannot be created safely in this
    // environment without a dedicated small filesystem. LinuxSelectedFilePort
    // maps every write/publish/sync refusal (including ENOSPC) to `Failed` and
    // parent-open failures to `Unavailable`; this test pins the app-level fake
    // outcome mapping and non-success state. Real OS ENOSPC remains unverified
    // and is not claimed as passing.
    for outcome in [
        SelectedFileWriteOutcome::Failed,
        SelectedFileWriteOutcome::Unavailable,
    ] {
        let dir = TempDir::new("fake-enospc")?;
        let target = dir.file("out.docx");
        let port = ScriptedFilePort::new(vec![WriteStep::Creation(not_created(outcome))]);
        let mut app = start_writer_app(
            ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
            |note| note,
        )?;
        app.on_pick_save_path(Some(target.clone()))?;
        open_docx(&mut app, "source.docx", &docx_with_text("original preview"))?;
        app.press("id:writer-copy")?;
        wait_text(
            &mut app,
            "id:writer-copy-error",
            "The copy could not be created; no file was written.",
        )?;
        assert_eq!(port.calls().len(), 1);
        assert!(!target.exists());
        assert_eq!(text(&app, "id:note-tab-1"), "#1 source.docx");
        assert_eq!(text(&app, "id:writer-preview-text"), "original preview");
        assert!(!present(&app, "id:writer-copy-pending")?);
        assert!(!present(&app, "id:writer-copy-running")?);
        assert!(enabled(&app, "id:writer-copy")?);
    }
    Ok(())
}

#[test]
fn writer_copy_feedback_lifecycle_and_save_result_clearing() -> Result<(), String> {
    run_in_engine(|| {
        let port = ScriptedFilePort::new(Vec::new());
        let (note, _open) = note_with_writer(port);
        note.finish_writer_copy_result(WriterCopyFeedback::Status(MessageId::WriterCopySaved));
        assert_eq!(
            note.writer_copy_status_id(),
            Some(MessageId::WriterCopySaved)
        );
        assert_eq!(note.writer_copy_error_id(), None);
        note.save_status.set(Some(MessageId::NoteSaveCancelled));
        note.save_phase.set(crate::note::SavePhase::Result);
        note.clear_save_result();
        assert_eq!(note.writer_copy_status_id(), None);
        assert_eq!(note.writer_copy_error_id(), None);
        assert_eq!(note.save_status.get_untracked(), None);
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::Idle);
        Ok(())
    })
}
