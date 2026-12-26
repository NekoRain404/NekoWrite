use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nekooffice_docs::Page;
use nekooffice_localization::MessageId;
use nekooffice_platform::SelectedFileWriteOutcome;
use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterPreview};

use crate::note::open_disk::{OpenKind, OpenPhase};
use crate::note::writer_copy::WriterCopyPhase;
use crate::note::writer_open::OpenedWriter;
use crate::note::{NoteUi, SavePhase};

use super::support::*;

fn note_with_writer(
    port: Arc<dyn nekooffice_platform::SelectedFilePort>,
) -> (NoteUi, nekooffice_docs::OpenId) {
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

fn start_pending_dialog_app(
    port: Arc<dyn nekooffice_platform::SelectedFilePort>,
    ticket: u64,
    target: PathBuf,
) -> Result<WriterApp, String> {
    start_writer_app(
        ports_with_selected(port, Arc::new(WordcraftCodec)),
        move |note| {
            note.session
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
            let captured = note
                .session
                .with(|session| session.capture_active_writer_copy())
                .expect("capture");
            note.open_ticket.set(ticket);
            let ui = note.writer_copy.with(|ui| *ui);
            ui.start_dialog(ticket, captured);
            let action_note = note;
            set_probe_action(move || {
                action_note.finish_writer_copy_dialog(ticket, Ok(Some(target.clone())))
            });
            note
        },
    )
}

#[test]
fn writer_copy_dialog_pending_real_tab_and_window_close_invalidate_without_worker()
-> Result<(), String> {
    for window_close in [false, true] {
        let dir = TempDir::new("copy-dialog-close")?;
        let target = dir.file("late.docx");
        let port = ScriptedFilePort::new(Vec::new());
        let mut app = start_pending_dialog_app(port.clone(), 7, target.clone())?;
        wait_present(&mut app, "id:writer-preview-panel")?;
        wait_present(&mut app, "id:writer-copy-pending")?;
        if window_close {
            app.press_window_close("main")?;
        } else {
            app.press("id:writer-preview-close")?;
        }
        wait_text(
            &mut app,
            "id:note-close-blocked",
            "Close cannot complete while a save is in progress; wait for the save to finish.",
        )?;
        assert!(present(&app, "id:writer-preview-panel")?);
        assert!(!present(&app, "id:note-close-prompt")?);
        if window_close {
            assert!(app.window_ids()?.contains(&"main".to_owned()));
        }
        // Late dialog answer after the real close invalidation must not start
        // a worker or write a file.
        app.press("id:writer-probe-action")?;
        wait_text(
            &mut app,
            "id:writer-copy-error",
            "The copy could not be started; no file was written.",
        )?;
        assert!(port.calls().is_empty());
        assert!(!target.exists());
        assert!(!present(&app, "id:note-close-blocked")?);
        assert!(present(&app, "id:writer-preview-panel")?);
        app.press("id:writer-preview-close")?;
        app.wait_for("id:note-home-open-writer")?;
    }
    Ok(())
}

#[test]
fn writer_open_pending_blocks_new_open_and_other_home_actions() -> Result<(), String> {
    let gate = Gate::new();
    let codec = ScriptedCodec::new(vec![CodecStep::Wait(
        gate.clone(),
        Ok(WriterPreview {
            text: "done".to_owned(),
            truncated: false,
        }),
    )]);
    let mut app = start_writer_app(ports_with_codec(codec.clone()), |note| note)?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    assert!(!enabled(&app, "id:note-home-open-writer")?);
    assert!(!enabled(&app, "id:note-home-open-file")?);
    let picks = app.picks().len();
    app.press("id:note-home-open-writer")?;
    assert_eq!(app.picks().len(), picks);
    app.answer_pick(vec![picked("first.docx", b"raw")])?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_text(
        &mut app,
        "id:note-open-reading",
        "Reading DOCX/ODT preview…",
    )?;
    assert!(!enabled(&app, "id:note-home-open-writer")?);
    app.press("id:note-home-open-writer")?;
    assert_eq!(app.picks().len(), picks);
    gate.release();
    app.wait_for("id:writer-preview-panel")?;
    assert_eq!(codec.call_count(), 1);
    Ok(())
}

#[test]
fn navigation_panel_tab_switch_and_late_worker_drop_writer_open_without_side_effects()
-> Result<(), String> {
    run_in_engine(|| {
        let codec = ScriptedCodec::new(Vec::new());
        let note = make_note(ports_with_codec(codec.clone()), 0);
        note.open_ticket.set(7);
        note.open_pending.set(true);
        note.open_kind.set(Some(OpenKind::WriterFile));
        note.open_phase.set(OpenPhase::DialogPending);
        note.panel_open.set(true);
        note.finish_open_writer_pick(7, vec![picked("late.docx", b"late")]);
        assert_eq!(
            note.open_error.get_untracked(),
            Some(MessageId::WriterOpenStateChanged)
        );
        assert!(!note.open_pending.get_untracked());
        assert!(note.session.with(|session| session.writer_tabs.is_empty()));
        assert!(
            note.session
                .with(|session| session.workspace.tabs().is_empty())
        );
        assert!(codec.calls().is_empty());

        note.panel_open.set(false);
        note.open_error.set(None);
        note.open_status.set(None);
        note.open_ticket.set(8);
        note.open_pending.set(true);
        note.open_kind.set(Some(OpenKind::WriterFile));
        note.open_phase.set(OpenPhase::DialogPending);
        note.finish_open_writer_pick(7, vec![picked("old.docx", b"old")]);
        assert!(note.open_pending.get_untracked());
        assert_eq!(note.open_ticket.get_untracked(), 8);
        assert!(note.open_error.get_untracked().is_none());

        note.open_pending.set(false);
        note.open_kind.set(None);
        note.open_phase.set(OpenPhase::Idle);
        note.open_ticket.set(9);
        note.open_pending.set(true);
        note.open_kind.set(Some(OpenKind::WriterFile));
        note.open_phase.set(OpenPhase::ReadingWriter);
        let stale = note;
        stale.finish_open_writer_worker(
            8,
            "late.docx".to_owned(),
            "late.docx".to_owned(),
            DocFileFormat::Docx,
            Arc::from(b"late".as_slice()),
            Ok(Ok(WriterPreview {
                text: "late".to_owned(),
                truncated: false,
            })),
        );
        assert!(note.open_pending.get_untracked());
        assert_eq!(note.open_phase.get_untracked(), OpenPhase::ReadingWriter);
        assert!(note.session.with(|session| session.writer_tabs.is_empty()));
        assert_eq!(codec.call_count(), 0);

        note.open_pending.set(false);
        note.open_phase.set(OpenPhase::Idle);
        note.open_kind.set(None);
        note.session
            .with(|session| session.show_page(Page::Templates))
            .expect("templates");
        note.sync();
        note.open_ticket.set(10);
        note.open_pending.set(true);
        note.open_kind.set(Some(OpenKind::WriterFile));
        note.open_phase.set(OpenPhase::DialogPending);
        note.finish_open_writer_pick(10, vec![picked("away.docx", b"away")]);
        assert_eq!(
            note.open_error.get_untracked(),
            Some(MessageId::WriterOpenStateChanged)
        );
        assert!(!note.open_pending.get_untracked());
        assert!(note.session.with(|session| session.writer_tabs.is_empty()));
        Ok(())
    })
}

#[test]
fn writer_open_pending_blocks_other_open_and_save_guards() -> Result<(), String> {
    run_in_engine(|| {
        let note = make_note(default_ports(), 0);
        note.save_phase.set(SavePhase::DialogPending);
        note.begin_open_writer_pick();
        assert!(!note.open_pending.get_untracked());
        note.save_phase.set(SavePhase::Idle);

        let (note, _open) = note_with_writer(ScriptedFilePort::new(Vec::new()));
        let captured = note
            .session
            .with(|session| session.capture_active_writer_copy())
            .expect("capture");
        note.open_ticket.set(7);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(7, captured);
        let before = note.open_ticket.get_untracked();
        note.begin_writer_copy();
        assert_eq!(note.open_ticket.get_untracked(), before);
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::DialogPending);
        note.open_pending.set(false);
        note.begin_open_writer_pick();
        assert!(!note.open_pending.get_untracked());
        note.finish_writer_copy_dialog(6, Ok(None));
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::DialogPending);
        assert_eq!(
            note.writer_copy.with(|ui| ui.ticket.get_untracked()),
            Some(7)
        );
        Ok(())
    })
}

#[test]
fn writer_copy_running_blocks_close_and_second_copy_and_settles_once() -> Result<(), String> {
    let dir = TempDir::new("copy-running")?;
    let target = dir.file("copy.docx");
    let gate = Gate::new();
    let created = real_created(DocFileFormat::Docx);
    let port = ScriptedFilePort::new(vec![WriteStep::Wait(gate.clone(), created)]);
    let mut app = start_writer_app(
        ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
        |note| note,
    )?;
    app.on_pick_save_path(Some(target))?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("source.docx", &docx_with_text("body"))])?;
    app.wait_for("id:writer-preview-panel")?;
    app.press("id:writer-copy")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_eq!(port.calls().len(), 1);
    assert!(!enabled(&app, "id:writer-copy")?);
    assert!(app.press("id:writer-copy").is_err());
    assert_eq!(port.calls().len(), 1);
    app.press("id:writer-preview-close")?;
    app.next_change(Duration::from_millis(20))?;
    assert!(present(&app, "id:writer-preview-panel")?);
    assert!(!present(&app, "id:note-close-prompt")?);
    gate.release();
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Copied the original file to the selected path.",
    )?;
    assert_eq!(port.calls().len(), 1);
    assert!(enabled(&app, "id:writer-copy")?);
    app.press("id:writer-preview-close")?;
    app.wait_for("id:note-home-open-writer")?;
    assert!(!present(&app, "id:writer-preview-panel")?);
    Ok(())
}

#[test]
fn writer_copy_late_worker_and_mismatched_ticket_are_ignored_without_retry() -> Result<(), String> {
    run_in_engine(|| {
        let port = ScriptedFilePort::new(Vec::new());
        let (note, _open) = note_with_writer(port.clone());
        let captured = note
            .session
            .with(|session| session.capture_active_writer_copy())
            .expect("capture");
        note.open_ticket.set(7);
        let ui = note.writer_copy.with(|ui| *ui);
        ui.start_dialog(7, captured);
        ui.phase.set(WriterCopyPhase::WorkerRunning);
        note.finish_writer_copy_worker(6, Ok((6, real_created(DocFileFormat::Docx))));
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::WorkerRunning);
        note.finish_writer_copy_worker(
            7,
            Ok((7, not_created(SelectedFileWriteOutcome::TargetExists))),
        );
        assert_eq!(
            note.writer_copy_error_id(),
            Some(MessageId::WriterCopyExists)
        );
        assert_eq!(note.writer_copy_phase(), WriterCopyPhase::Result);
        assert!(port.calls().is_empty());
        Ok(())
    })
}
