use std::sync::Arc;
use std::time::Duration;

use nekooffice_docs::{ActiveView, DocumentFormat, DocumentId, OpenResult, Page, WriterFormat};
use nekooffice_localization::MessageId;
use nekooffice_writer::{DocFileFormat, WriterCodecError, WriterPreview};

use crate::note::writer_open::{OpenedWriter, WriterOpenError};
use crate::note::writer_session::WriterSessionError;
use crate::note::{NoteKind, NoteSeed, NoteSession};

use super::support::*;

fn opened_bytes(bytes: &[u8]) -> OpenedWriter {
    OpenedWriter {
        title: "a.docx".to_owned(),
        leaf: "a.docx".to_owned(),
        format: DocFileFormat::Docx,
        preview: WriterPreview {
            text: "x".to_owned(),
            truncated: false,
        },
        original: Arc::from(bytes.to_vec()),
    }
}

fn open_short(session: &mut NoteSession) -> nekooffice_docs::OpenId {
    session
        .open_writer_preview(opened_bytes(b"x"))
        .expect("open writer")
}

#[test]
fn writer_picker_status_too_large_precedes_extension_and_invalid_bytes() -> Result<(), String> {
    let mut app = start_writer_app(default_ports(), |note| note)?;
    let cases: Vec<(nsh_core::picker::PickedFile, &str, bool)> = vec![
        (
            picked_too_large("bad.doc", 8_388_609),
            "The selected document exceeds the preview size or archive limits; no tab was created.",
            false,
        ),
        (
            picked_too_large("big.docx", 8_388_609),
            "The selected document exceeds the preview size or archive limits; no tab was created.",
            false,
        ),
        (
            picked("notes.doc", b"x"),
            "Only .docx and .odt files can be opened in this preview.",
            false,
        ),
        (
            picked("notes.docx.txt", b"x"),
            "Only .docx and .odt files can be opened in this preview.",
            false,
        ),
        (
            picked("noext", b"x"),
            "Only .docx and .odt files can be opened in this preview.",
            false,
        ),
        (
            picked("broken.docx", b"not a zip"),
            "The selected file is not a valid DOCX or ODT document; no tab was created.",
            false,
        ),
        (
            picked("wrong.odt", &docx_with_text("x")),
            "The selected file is not a valid DOCX or ODT document; no tab was created.",
            false,
        ),
        (
            picked("secret.docx", &b"\xFF\xFEbroken"[..]),
            "The selected file is not a valid DOCX or ODT document; no tab was created.",
            false,
        ),
    ];
    for (file, expected, _) in cases {
        app.press("id:note-home-open-writer")?;
        app.wait_for("id:note-open-pending")?;
        app.answer_pick(vec![file])?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(!present(&app, "id:writer-preview-panel")?);
    }
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "Open cancelled; no tab was created.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn writer_codec_errors_map_exactly_and_never_create_tabs() -> Result<(), String> {
    let codec = ScriptedCodec::new(vec![
        CodecStep::Return(Err(WriterCodecError::TooLarge)),
        CodecStep::Return(Err(WriterCodecError::InvalidDocument)),
        CodecStep::Return(Err(WriterCodecError::PasswordProtected)),
        CodecStep::Return(Err(WriterCodecError::Unsupported)),
        CodecStep::Return(Err(WriterCodecError::Unavailable)),
        CodecStep::Panic,
    ]);
    let mut app = start_writer_app(ports_with_codec(codec.clone()), |note| note)?;
    let expected = [
        "The selected document exceeds the preview size or archive limits; no tab was created.",
        "The selected file is not a valid DOCX or ODT document; no tab was created.",
        "Password-protected documents are not supported in this preview; no tab was created.",
        "The document preview could not be prepared; no tab was created.",
        "The document preview could not be prepared; no tab was created.",
        "The document preview could not be prepared; no tab was created.",
    ];
    for error in expected {
        app.press("id:note-home-open-writer")?;
        app.wait_for("id:note-open-pending")?;
        let pick = picked("file.docx", &docx_with_text("x"));
        app.answer_pick(vec![pick])?;
        wait_text(&mut app, "id:note-open-error", error)?;
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(!present(&app, "id:note-open-pending")?);
        assert!(!present(&app, "id:note-open-reading")?);
    }
    assert_eq!(codec.call_count(), 6);
    Ok(())
}

#[test]
fn writer_worker_state_change_reports_state_changed_without_tab_and_keeps_old_tab()
-> Result<(), String> {
    let gate = Gate::new();
    let codec = ScriptedCodec::new(vec![CodecStep::Wait(
        gate.clone(),
        Ok(WriterPreview {
            text: "late preview".to_owned(),
            truncated: false,
        }),
    )]);
    let mut app = start_writer_app(ports_with_codec(codec.clone()), move |note| {
        let old = note
            .session
            .with(|session| session.new_note(NoteKind::Md))
            .expect("old note");
        let generation = note
            .session
            .with(|session| session.mount_editor(old))
            .expect("mount old note");
        note.session
            .with(|session| session.edit_from_editor(old, generation, None, "old body"))
            .expect("edit old note");
        note.session
            .with(|session| session.show_page(Page::Home))
            .expect("show home");
        note.sync();
        let action_note = note;
        // Opening a panel while the worker is still parsing must invalidate it.
        set_probe_action(move || action_note.panel_open.set(true));
        note
    })?;
    wait_present(&mut app, "id:note-home-open-writer")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("during.docx", &docx_with_text("new preview"))])?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_text(
        &mut app,
        "id:note-open-reading",
        "Reading DOCX/ODT preview…",
    )?;
    app.press("id:writer-probe-action")?;
    gate.release();
    wait_text(
        &mut app,
        "id:note-open-error",
        "The document could not be opened because the window changed; no tab was created.",
    )?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:writer-preview-panel")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert_eq!(codec.call_count(), 1);
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(
        app.screen()
            .input_field_text("id:note-editor")?
            .unwrap_or(""),
        "old body"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    Ok(())
}

#[test]
fn writer_session_errors_map_exactly_without_tab_or_sequence_consumption() {
    let mut session = NoteSession::new(NoteSeed::default());
    let existing = session.new_note(NoteKind::Md).expect("existing note");
    let format = DocumentFormat::Writer(WriterFormat::Doc);
    let cases = [
        (
            WriterSessionError::PromptActive,
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::InputPending(existing),
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::SequenceExhausted,
            MessageId::WriterOpenExhausted,
        ),
        (
            WriterSessionError::LimitReached,
            MessageId::WriterOpenLimitReached,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::Opened(existing)),
            MessageId::WriterOpenFailed,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::Activated(existing)),
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::AlreadyOpen(existing)),
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::FormatConflict(existing, format, format)),
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::InputPending(existing)),
            MessageId::WriterOpenStateChanged,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::CreationNotAllowed(format)),
            MessageId::WriterOpenFailed,
        ),
        (
            WriterSessionError::OpenRejected(OpenResult::IdentityExhausted),
            MessageId::WriterOpenExhausted,
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.message_id(), expected, "{error:?}");
        assert_eq!(error.to_open_error().message_id(), expected, "{error:?}");
    }

    let mut sequence = NoteSession::new(NoteSeed::default());
    sequence.next_document_seq = u64::MAX;
    let before_display = sequence.next_display_number;
    assert_eq!(
        sequence
            .open_writer_preview(opened_bytes(b"x"))
            .unwrap_err(),
        WriterSessionError::SequenceExhausted
    );
    assert!(sequence.writer_tabs.is_empty());
    assert!(sequence.workspace.tabs().is_empty());
    assert_eq!(sequence.next_document_seq, u64::MAX);
    assert_eq!(sequence.next_display_number, before_display);

    let mut duplicate = NoteSession::new(NoteSeed::default());
    let sentinel = match duplicate.workspace.open_document(
        DocumentId::new("writer-2"),
        "Existing",
        WriterFormat::Doc,
    ) {
        OpenResult::Opened(open) => open,
        other => panic!("unexpected open result: {other:?}"),
    };
    duplicate.next_document_seq = 1;
    let display_before = duplicate.next_display_number;
    let error = duplicate
        .open_writer_preview(opened_bytes(b"x"))
        .unwrap_err();
    assert_eq!(
        error,
        WriterSessionError::OpenRejected(OpenResult::AlreadyOpen(sentinel))
    );
    assert_eq!(duplicate.next_document_seq, 1);
    assert_eq!(duplicate.next_display_number, display_before);
    assert!(duplicate.writer_tabs.is_empty());
    assert_eq!(
        duplicate
            .workspace
            .snapshot(sentinel)
            .expect("sentinel")
            .title,
        "Existing"
    );
    assert_eq!(duplicate.workspace.active(), ActiveView::Document(sentinel));
}

#[test]
fn writer_open_limit_reaches_eight_tabs_and_thirty_two_mib() {
    let mut session = NoteSession::new(NoteSeed::default());
    for _ in 0..8 {
        open_short(&mut session);
    }
    assert_eq!(session.writer_tabs.len(), 8);
    let seq = session.next_document_seq;
    let display = session.next_display_number;
    assert_eq!(
        session.open_writer_preview(opened_bytes(b"x")).unwrap_err(),
        WriterSessionError::LimitReached
    );
    assert_eq!(session.writer_tabs.len(), 8);
    assert_eq!(session.workspace.tabs().len(), 8);
    assert_eq!(session.next_document_seq, seq);
    assert_eq!(session.next_display_number, display);

    let mut bytes = NoteSession::new(NoteSeed::default());
    let eight_mib = vec![0u8; nekooffice_writer::MAX_WRITER_FILE_BYTES];
    for _ in 0..4 {
        bytes
            .open_writer_preview(opened_bytes(&eight_mib))
            .expect("open within total");
    }
    assert_eq!(
        bytes.open_writer_preview(opened_bytes(b"x")).unwrap_err(),
        WriterSessionError::LimitReached
    );
    assert_eq!(bytes.writer_tabs.len(), 4);
    assert_eq!(bytes.workspace.tabs().len(), 4);
}

#[test]
fn writer_session_open_rejects_prompt_and_input_pending_without_sequence_use() {
    let mut session = NoteSession::new(NoteSeed::default());
    let note = session.new_note(NoteKind::Md).expect("note");
    let generation = session.mount_editor(note).expect("mount");
    session
        .edit_from_editor(note, generation, None, "dirty")
        .expect("edit");
    session.begin_close_tab(note).expect("close prompt");
    assert!(session.prompt.is_some());
    let seq = session.next_document_seq;
    let display = session.next_display_number;
    assert_eq!(
        session.open_writer_preview(opened_bytes(b"x")).unwrap_err(),
        WriterSessionError::PromptActive
    );
    assert_eq!(session.next_document_seq, seq);
    assert_eq!(session.next_display_number, display);
    assert!(session.writer_tabs.is_empty());
    assert_eq!(session.workspace.tabs().len(), 1);

    let mut pending = NoteSession::new(NoteSeed::default());
    let note = pending.new_note(NoteKind::Md).expect("note");
    let generation = pending.mount_editor(note).expect("mount");
    pending
        .composition_started(note, generation)
        .expect("composition");
    let seq = pending.next_document_seq;
    let display = pending.next_display_number;
    assert_eq!(
        pending.open_writer_preview(opened_bytes(b"x")).unwrap_err(),
        WriterSessionError::InputPending(note)
    );
    assert_eq!(pending.next_document_seq, seq);
    assert_eq!(pending.next_display_number, display);
    assert!(pending.writer_tabs.is_empty());
    assert_eq!(pending.view().active, ActiveView::Document(note));
}

#[test]
fn writer_open_error_variants_map_to_frozen_message_ids() {
    let cases = [
        (WriterOpenError::TooLarge, MessageId::WriterOpenTooLarge),
        (
            WriterOpenError::UnsupportedExtension,
            MessageId::WriterOpenUnsupported,
        ),
        (WriterOpenError::Unreadable, MessageId::WriterOpenFailed),
        (
            WriterOpenError::InvalidDocument,
            MessageId::WriterOpenInvalid,
        ),
        (
            WriterOpenError::PasswordProtected,
            MessageId::WriterOpenPasswordProtected,
        ),
        (WriterOpenError::Unsupported, MessageId::WriterOpenFailed),
        (
            WriterOpenError::CodecUnavailable,
            MessageId::WriterOpenFailed,
        ),
        (WriterOpenError::WorkerFailed, MessageId::WriterOpenFailed),
        (
            WriterOpenError::StateChanged,
            MessageId::WriterOpenStateChanged,
        ),
        (WriterOpenError::Cancelled, MessageId::WriterOpenCancelled),
        (
            WriterOpenError::TicketExhausted,
            MessageId::WriterOpenExhausted,
        ),
        (
            WriterOpenError::SequenceExhausted,
            MessageId::WriterOpenExhausted,
        ),
        (
            WriterOpenError::LimitReached,
            MessageId::WriterOpenLimitReached,
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.message_id(), expected, "{error:?}");
    }
}
