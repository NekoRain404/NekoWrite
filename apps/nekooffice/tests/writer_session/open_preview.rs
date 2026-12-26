use std::ffi::OsStr;
use std::sync::Arc;
use std::time::Duration;

use nekooffice_docs::{ActiveView, WriterFormat};
use nekooffice_platform::LinuxSelectedFilePort;
use nekooffice_writer::{DocFileFormat, WordcraftCodec, WriterPreview};
use nsh_core::picker::Pick;

use crate::note::writer_open::OpenedWriter;
use crate::note::{NoteSeed, NoteSession, TabKind, TabTitleKind};

use super::support::*;

fn opened(
    title: &str,
    leaf: &str,
    format: DocFileFormat,
    text: &str,
    truncated: bool,
    bytes: &[u8],
) -> OpenedWriter {
    OpenedWriter {
        title: title.to_owned(),
        leaf: leaf.to_owned(),
        format,
        preview: WriterPreview {
            text: text.to_owned(),
            truncated,
        },
        original: Arc::from(bytes.to_vec()),
    }
}

#[test]
fn open_writer_creates_clean_readonly_preview_tab_without_note_state() {
    let mut session = NoteSession::new(NoteSeed::default());
    let bytes = docx_with_text("Visible body");
    let open = session
        .open_writer_preview(opened(
            "Report.DOCX",
            "Report.DOCX",
            DocFileFormat::Docx,
            "Visible body",
            false,
            &bytes,
        ))
        .expect("open writer");
    let view = session.view();
    assert_eq!(view.active, ActiveView::Document(open));
    assert_eq!(view.tabs.len(), 1);
    let tab = &view.tabs[0];
    assert_eq!(tab.open, open);
    assert_eq!(tab.display, 1);
    assert_eq!(tab.kind, TabKind::Writer);
    assert_eq!(tab.title_kind, TabTitleKind::Literal);
    assert_eq!(tab.title, "Report.DOCX");
    assert!(!tab.dirty);
    assert!(!tab.input_pending);
    assert!(!tab.target_bound);
    assert!(!tab.reconciling);
    assert_eq!(tab.revision.get(), 0);

    let active = view.active_writer.expect("active writer");
    assert_eq!(active.open, open);
    assert_eq!(active.display, 1);
    assert_eq!(active.title, "Report.DOCX");
    assert_eq!(active.format, DocFileFormat::Docx);
    assert_eq!(active.preview, "Visible body");
    assert!(!active.truncated);
    assert_eq!(active.source_bytes_len, bytes.len());
    assert!(view.active_doc.is_none());
    assert!(view.active_tex.is_none());

    let snapshot = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snapshot.format, WriterFormat::Doc);
    assert_eq!(snapshot.title, "Report.DOCX");
    assert_eq!(snapshot.revision.get(), 0);
    assert!(!snapshot.dirty);
    assert!(snapshot.target.is_none());
    assert!(session.tabs.is_empty());
    assert!(session.tex_tabs.is_empty());
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert!(session.disk_documents.is_empty());
    let state = &session.writer_tabs[&open];
    assert_eq!(state.leaf, "Report.DOCX");
    assert_eq!(state.original.as_ref(), bytes.as_slice());
    assert_eq!(session.pending_token(open), None);
    assert_eq!(session.mount_editor(open), None);
}

#[test]
fn home_open_writer_requests_one_bounded_docx_or_odt_file_and_opens_preview() -> Result<(), String>
{
    let mut app = start_writer_app(default_ports(), |note| note)?;
    assert_eq!(text(&app, "id:note-home-open-writer"), "Open DOCX/ODT…");
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    assert_eq!(
        text(&app, "id:note-open-pending"),
        "Waiting for a DOCX or ODT file…"
    );
    assert!(matches!(
        app.pending_pick(),
        Some(Pick::Files(request))
            if request.limit == 1
                && !request.multiple()
                && !request.folder
                && request.max_size == Some(8_388_608)
                && request.filters.len() == 1
                && request.filters[0].name == "DOCX/ODT"
                && request.filters[0].extensions == vec!["docx", "odt"]
    ));
    let pick_count = app.picks().len();
    app.press("id:note-home-open-writer")?;
    assert_eq!(app.picks().len(), pick_count);
    assert!(!enabled(&app, "id:note-home-open-writer")?);

    let docx = docx_with_text("Visible body");
    app.answer_pick(vec![picked("dir/Report.DOCX", &docx)])?;
    app.wait_for("id:writer-preview-panel")?;
    wait_text(&mut app, "id:writer-preview-format", "DOCX")?;
    wait_text(&mut app, "id:writer-preview-title", "Report.DOCX")?;
    wait_text(&mut app, "id:writer-preview-text", "Visible body")?;
    assert_eq!(
        text(&app, "id:writer-preview-badge"),
        "Read-only text preview"
    );
    assert!(
        text(&app, "id:writer-preview-notice").contains("hidden text"),
        "notice must mention hidden text"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Report.DOCX");
    assert!(!present(&app, "id:writer-preview-truncated")?);
    assert!(present(&app, "id:writer-copy")?);
    assert!(!present(&app, "id:note-document-panel")?);
    assert!(!present(&app, "id:tex-document-panel")?);
    for selector in [
        "id:note-save",
        "id:note-save-copy",
        "id:note-rename",
        "id:note-history",
    ] {
        assert!(!present(&app, selector)?, "{selector}");
    }

    app.press("id:writer-preview-close")?;
    app.wait_for("id:note-home-open-writer")?;
    assert!(!present(&app, "id:writer-preview-panel")?);
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    let odt = odt_with_text("ODT body");
    app.answer_pick(vec![picked("chapter.odt", &odt)])?;
    app.wait_for("id:writer-preview-panel")?;
    wait_text(&mut app, "id:writer-preview-format", "ODT")?;
    wait_text(&mut app, "id:writer-preview-text", "ODT body")?;
    wait_text(&mut app, "id:note-tab-2", "#2 chapter.odt")?;
    Ok(())
}

#[test]
fn writer_open_shows_writer_pending_and_reading_text_not_note_text() -> Result<(), String> {
    let gate = Gate::new();
    let codec = ScriptedCodec::new(vec![CodecStep::Wait(
        gate.clone(),
        Ok(WriterPreview {
            text: "Waited preview".to_owned(),
            truncated: true,
        }),
    )]);
    let mut app = start_writer_app(ports_with_codec(codec.clone()), |note| note)?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    assert_eq!(
        text(&app, "id:note-open-pending"),
        "Waiting for a DOCX or ODT file…"
    );
    assert!(!text(&app, "id:note-open-pending").contains("Waiting for a file selection"));
    app.answer_pick(vec![picked("read.docx", b"raw")])?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_text(
        &mut app,
        "id:note-open-reading",
        "Reading DOCX/ODT preview…",
    )?;
    assert!(!text(&app, "id:note-open-reading").contains("Reading file"));
    gate.release();
    app.wait_for("id:writer-preview-panel")?;
    wait_text(&mut app, "id:writer-preview-text", "Waited preview")?;
    assert!(present(&app, "id:writer-preview-truncated")?);
    assert!(text(&app, "id:writer-preview-truncated").contains("262,144"));
    let calls = codec.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].format, DocFileFormat::Docx);
    assert_eq!(calls[0].max_chars, 262_144);
    assert_eq!(calls[0].bytes_len, 3);
    Ok(())
}

#[test]
fn open_writer_empty_docx_preview_is_allowed() -> Result<(), String> {
    let mut app = start_writer_app(default_ports(), |note| note)?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("empty.docx", &docx_with_text(""))])?;
    app.wait_for("id:writer-preview-panel")?;
    assert_eq!(text(&app, "id:writer-preview-text"), "");
    assert!(!present(&app, "id:writer-preview-truncated")?);
    Ok(())
}

#[test]
fn writer_ui_preserves_raw_leaf_for_prefill_and_escapes_display_title() -> Result<(), String> {
    let raw_leaf = "weird\u{202E}\u{0001}.DOCX";
    let picked_name = format!("dir\\{raw_leaf}");
    let mut app = start_writer_app(default_ports(), |note| note)?;
    app.on_pick_save_path(None)?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked(&picked_name, &docx_with_text("Body"))])?;
    app.wait_for("id:writer-preview-panel")?;
    let expected_title = nekooffice_migration::escape_inventory_display(OsStr::new(raw_leaf));
    assert_ne!(expected_title, raw_leaf);
    wait_text(&mut app, "id:writer-preview-title", &expected_title)?;
    wait_text(&mut app, "id:note-tab-1", &format!("#1 {expected_title}"))?;
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Save a copy cancelled; no file was written.",
    )?;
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
    assert_eq!(dialogs[0].file_name.as_deref(), Some(raw_leaf));
    assert_ne!(
        dialogs[0].file_name.as_deref(),
        Some(expected_title.as_str())
    );
    assert_eq!(dialogs[0].filters[0].extensions, vec!["docx"]);
    Ok(())
}

#[test]
fn writer_ui_hidden_text_is_omitted_and_copy_keeps_original_bytes() -> Result<(), String> {
    let dir = TempDir::new("hidden-ui")?;
    let target = dir.file("copy.docx");
    let source = docx_bytes(
        r#"<w:p><w:r><w:t>Visible</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>HIDDEN_UI_CANARY</w:t></w:r></w:p>"#,
    );
    let mut app = start_writer_app(
        ports_with_selected(
            Arc::new(LinuxSelectedFilePort::new()),
            Arc::new(WordcraftCodec),
        ),
        |note| note,
    )?;
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:note-home-open-writer")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("hidden.docx", &source)])?;
    app.wait_for("id:writer-preview-panel")?;
    wait_text(&mut app, "id:writer-preview-text", "Visible")?;
    assert!(!text(&app, "id:writer-preview-text").contains("HIDDEN_UI_CANARY"));
    assert!(text(&app, "id:writer-preview-notice").contains("hidden text"));
    app.press("id:writer-copy")?;
    wait_text(
        &mut app,
        "id:writer-copy-status",
        "Copied the original file to the selected path.",
    )?;
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        source
    );
    assert!(present(&app, "id:writer-preview-panel")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 hidden.docx");
    assert!(!text(&app, "id:note-tab-1").contains('•'));
    Ok(())
}
