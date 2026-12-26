use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_docs::WriterFormat;
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterPreview};

use crate::note::writer_copy::{CapturedWriterCopy, WriterCopyContext};
use crate::note::writer_open::OpenedWriter;
use crate::note::writer_session::{WriterCopyCaptureError, WriterTabState};
use crate::note::{NoteSeed, NoteSession};

use super::support::*;

fn open_docx(app: &mut nsh_testing::Headless, name: &str, bytes: &[u8]) -> Result<(), String> {
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked(name, bytes)])?;
    app.wait_for("id:writer-preview-panel")?;
    Ok(())
}

#[test]
fn session_capture_preserves_raw_leaf_and_original_bytes() {
    let mut session = NoteSession::new(NoteSeed::default());
    let raw_leaf = "weird\u{202E}.docx";
    let title = "weird\\u{202E}.docx";
    let bytes = b"original-bytes";
    let open = session
        .open_writer_preview(OpenedWriter {
            title: title.to_owned(),
            leaf: raw_leaf.to_owned(),
            format: DocFileFormat::Docx,
            preview: WriterPreview {
                text: "preview".to_owned(),
                truncated: false,
            },
            original: Arc::from(bytes.as_slice()),
        })
        .expect("open writer");
    let captured = session.capture_active_writer_copy().expect("capture");
    assert_eq!(captured.open, open);
    assert_eq!(captured.display, 1);
    assert_eq!(captured.format, DocFileFormat::Docx);
    assert_eq!(captured.leaf, raw_leaf);
    assert_ne!(captured.leaf, title);
    assert_eq!(captured.bytes.as_ref(), bytes);
    assert!(Arc::ptr_eq(
        &captured.bytes,
        &session.writer_tabs[&open].original
    ));
    let snapshot = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snapshot.format, WriterFormat::Doc);
    assert_eq!(snapshot.revision.get(), 0);
    assert!(!snapshot.dirty);
    assert!(snapshot.target.is_none());
}

#[test]
fn writer_copy_writes_exact_original_bytes_and_leaves_tab_clean() -> Result<(), String> {
    let dir = TempDir::new("copy-success")?;
    let source_bytes = docx_with_text("Copy me exactly");
    let source_path = dir.file("source.docx");
    std::fs::write(&source_path, &source_bytes).map_err(|error| error.to_string())?;
    let target = dir.file("copy-of-source.docx");
    let mut app = start_writer_app(
        ports_with_selected(
            Arc::new(LinuxSelectedFilePort::new()),
            Arc::new(WordcraftCodec),
        ),
        |note| note,
    )?;
    app.on_pick_save_path(Some(target.clone()))?;
    open_docx(&mut app, "dir/Report.DOCX", &source_bytes)?;
    assert!(enabled(&app, "id:writer-copy")?);
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Copied the original file to the selected path.",
    )?;
    assert!(!present(&app, "id:writer-copy-error")?);
    assert!(!present(&app, "id:writer-copy-pending")?);
    assert!(!present(&app, "id:writer-copy-running")?);
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        source_bytes
    );
    assert_eq!(
        std::fs::read(&source_path).map_err(|error| error.to_string())?,
        source_bytes
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Report.DOCX");
    assert!(!text(&app, "id:note-tab-1").contains('•'));
    assert!(!present(&app, "id:note-save")?);
    assert!(!present(&app, "id:note-save-copy")?);
    assert!(enabled(&app, "id:writer-copy")?);
    let dialogs: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            nsh_core::file_dialog::FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(dialogs.len(), 1);
    assert_eq!(dialogs[0].title.as_deref(), Some("Save a copy"));
    assert_eq!(dialogs[0].button_label.as_deref(), Some("Save a copy"));
    assert_eq!(dialogs[0].file_name.as_deref(), Some("Report.DOCX"));
    assert_eq!(dialogs[0].filters.len(), 1);
    assert_eq!(dialogs[0].filters[0].name, "DOCX");
    assert_eq!(dialogs[0].filters[0].extensions, vec!["docx"]);
    Ok(())
}

#[test]
fn writer_copy_odt_keeps_odt_filter_raw_leaf_and_bytes() -> Result<(), String> {
    let dir = TempDir::new("copy-odt")?;
    let source_bytes = odt_with_text("ODT copy body");
    let target = dir.file("copy.odt");
    let port = ScriptedFilePort::new(vec![WriteStep::Creation(real_created(DocFileFormat::Odt))]);
    let mut app = start_writer_app(
        ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
        |note| note,
    )?;
    app.on_pick_save_path(Some(target))?;
    open_docx(&mut app, "chapter.ODT", &source_bytes)?;
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Copied the original file to the selected path.",
    )?;
    let calls = port.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].leaf, "copy.odt");
    assert_eq!(calls[0].bytes, source_bytes);
    let dialogs: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            nsh_core::file_dialog::FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(dialogs.len(), 1);
    assert_eq!(dialogs[0].file_name.as_deref(), Some("chapter.ODT"));
    assert_eq!(dialogs[0].filters[0].name, "ODT");
    assert_eq!(dialogs[0].filters[0].extensions, vec!["odt"]);
    Ok(())
}

#[test]
fn writer_copy_dialog_cancel_writes_zero() -> Result<(), String> {
    let port = ScriptedFilePort::new(vec![WriteStep::Creation(real_created(DocFileFormat::Docx))]);
    let mut app = start_writer_app(
        ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
        |note| note,
    )?;
    app.on_pick_save_path(None)?;
    open_docx(&mut app, "source.docx", &docx_with_text("body"))?;
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Save a copy cancelled; no file was written.",
    )?;
    assert!(port.calls().is_empty());
    assert!(!present(&app, "id:writer-copy-error")?);
    assert!(!present(&app, "id:writer-copy-pending")?);
    assert!(!present(&app, "id:writer-copy-running")?);
    assert!(enabled(&app, "id:writer-copy")?);
    Ok(())
}

#[test]
fn writer_copy_wrong_extension_rejected_before_port() -> Result<(), String> {
    let dir = TempDir::new("copy-wrong-ext")?;
    let target: PathBuf = dir.file("copy.odt");
    let port = ScriptedFilePort::new(vec![WriteStep::Creation(real_created(DocFileFormat::Docx))]);
    let mut app = start_writer_app(
        ports_with_selected(port.clone(), Arc::new(WordcraftCodec)),
        |note| note,
    )?;
    app.on_pick_save_path(Some(target.clone()))?;
    open_docx(&mut app, "source.docx", &docx_with_text("body"))?;
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-error",
        "The selected file name must keep the original .docx or .odt extension; no file was written.",
    )?;
    assert!(port.calls().is_empty());
    assert!(!target.exists());
    assert!(!present(&app, "id:writer-copy-status")?);
    Ok(())
}

#[test]
fn writer_debug_outputs_redact_title_leaf_body_bytes_and_target_path() -> Result<(), String> {
    let leaf = "CANARY_LEAF\u{202E}.docx";
    let title = "CANARY_TITLE.docx";
    let preview_text = "CANARY_PREVIEW_BODY";
    let bytes = b"CANARY_ORIGINAL_BYTES";
    let mut session = NoteSession::new(NoteSeed::default());
    let opened = OpenedWriter {
        title: title.to_owned(),
        leaf: leaf.to_owned(),
        format: DocFileFormat::Docx,
        preview: WriterPreview {
            text: preview_text.to_owned(),
            truncated: false,
        },
        original: Arc::from(bytes.as_slice()),
    };
    let opened_debug = format!("{opened:?}");
    let open = session.open_writer_preview(opened).expect("open writer");
    let captured = session.capture_active_writer_copy().expect("capture");
    let captured_debug = format!("{captured:?}");
    let target =
        SelectedFileTarget::new_docx("/tmp/SECRET_TARGET_PATH_CANARY.docx").expect("target");
    let context = WriterCopyContext {
        ticket: 7,
        captured: captured.clone(),
        target: Some(target),
        invalidated: false,
    };
    let context_debug = format!("{context:?}");
    let view = session.view();
    let active_debug = format!("{:?}", view.active_writer.expect("active writer"));
    let tab_state: &WriterTabState = &session.writer_tabs[&open];
    let tab_debug = format!("{tab_state:?}");
    let canaries = [
        leaf,
        title,
        preview_text,
        std::str::from_utf8(bytes).expect("utf8"),
        "SECRET_TARGET_PATH_CANARY",
    ];
    for (label, debug) in [
        ("opened", opened_debug.as_str()),
        ("captured", captured_debug.as_str()),
        ("context", context_debug.as_str()),
        ("active", active_debug.as_str()),
        ("tab", tab_debug.as_str()),
    ] {
        for canary in canaries {
            assert!(!debug.contains(canary), "{label} leaked {canary}: {debug}");
        }
        assert!(
            debug.contains("len") || debug.contains("extras"),
            "{label}: {debug}"
        );
    }
    let _: CapturedWriterCopy = captured;
    let _ = open;
    Ok(())
}

#[test]
fn writer_capture_reports_no_active_writer_and_too_large() -> Result<(), String> {
    let mut session = NoteSession::new(NoteSeed::default());
    assert_eq!(
        session.capture_active_writer_copy().unwrap_err(),
        WriterCopyCaptureError::NoActiveWriter
    );
    let big = vec![1u8; nekooffice_writer::MAX_WRITER_FILE_BYTES + 1];
    let open = session
        .open_writer_preview(OpenedWriter {
            title: "big.docx".to_owned(),
            leaf: "big.docx".to_owned(),
            format: DocFileFormat::Docx,
            preview: WriterPreview {
                text: "x".to_owned(),
                truncated: false,
            },
            original: Arc::from(big.as_slice()),
        })
        .expect("open big writer");
    assert_eq!(
        session.capture_active_writer_copy().unwrap_err(),
        WriterCopyCaptureError::TooLarge
    );
    let _ = open;
    Ok(())
}

#[test]
fn writer_real_linux_port_creates_docx_odt_and_refuses_unsafe_targets() -> Result<(), String> {
    let dir = TempDir::new("real-targets")?;
    let port = LinuxSelectedFilePort::new();
    for (name, is_docx) in [("ok.docx", true), ("ok.odt", false)] {
        let path = dir.file(name);
        let target = if is_docx {
            SelectedFileTarget::new_docx(path.clone().into_os_string())
        } else {
            SelectedFileTarget::new_odt(path.clone().into_os_string())
        }
        .map_err(|error| format!("{error:?}"))?;
        let request = SelectedFileWriteRequest::new(target, b"exact-writer-bytes".to_vec(), 1)
            .map_err(|error| format!("{error:?}"))?;
        let creation = port.write_new_file_with_baseline(&request, &CancelFlag::new());
        assert!(creation.created_baseline().is_some(), "{name}");
        assert_eq!(
            std::fs::read(&path).map_err(|error| error.to_string())?,
            b"exact-writer-bytes"
        );
        let existing = SelectedFileWriteRequest::new(
            request.target().clone(),
            b"must-not-overwrite".to_vec(),
            2,
        )
        .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            port.write_new_file(&existing, &CancelFlag::new()),
            SelectedFileWriteOutcome::TargetExists,
            "{name}"
        );
        assert_eq!(
            std::fs::read(&path).map_err(|error| error.to_string())?,
            b"exact-writer-bytes"
        );
    }
    let missing = dir.file("missing").join("x.docx");
    let request = SelectedFileWriteRequest::new(
        SelectedFileTarget::new_docx(missing.into_os_string()).map_err(|e| format!("{e:?}"))?,
        b"x".to_vec(),
        1,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        port.write_new_file(&request, &CancelFlag::new()),
        SelectedFileWriteOutcome::ParentMissing
    );
    let file = dir.file("not-dir");
    std::fs::write(&file, b"x").map_err(|error| error.to_string())?;
    let request = SelectedFileWriteRequest::new(
        SelectedFileTarget::new_odt(file.join("x.odt").into_os_string())
            .map_err(|e| format!("{e:?}"))?,
        b"x".to_vec(),
        1,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        port.write_new_file(&request, &CancelFlag::new()),
        SelectedFileWriteOutcome::ParentNotDirectory
    );
    let outside = dir.file("outside.docx");
    std::fs::write(&outside, b"outside-bytes").map_err(|error| error.to_string())?;
    let link = dir.file("link.docx");
    symlink(&outside, &link).map_err(|error| error.to_string())?;
    let request = SelectedFileWriteRequest::new(
        SelectedFileTarget::new_docx(link.into_os_string()).map_err(|e| format!("{e:?}"))?,
        b"new".to_vec(),
        1,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        port.write_new_file(&request, &CancelFlag::new()),
        SelectedFileWriteOutcome::TargetExists
    );
    assert_eq!(
        std::fs::read(&outside).map_err(|error| error.to_string())?,
        b"outside-bytes"
    );
    let real = dir.file("real-dir");
    std::fs::create_dir(&real).map_err(|error| error.to_string())?;
    let linked_dir = dir.file("linked-dir");
    symlink(&real, &linked_dir).map_err(|error| error.to_string())?;
    let request = SelectedFileWriteRequest::new(
        SelectedFileTarget::new_odt(linked_dir.join("x.odt").into_os_string())
            .map_err(|e| format!("{e:?}"))?,
        b"x".to_vec(),
        1,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        port.write_new_file(&request, &CancelFlag::new()),
        SelectedFileWriteOutcome::UnsafePath
    );
    Ok(())
}
