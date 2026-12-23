//! Mixed document-format identity tests (NKO-102 format slice).
//!
//! One explicit format fact source owns Writer formats plus Sheet, Slide and
//! Pdf. Non-Writer tabs must never expose a Writer mode, PDF stays open-only,
//! and every kind shares the existing session, save and close queues.

use nekooffice_docs::{
    ActiveView, CloseAnswer, CloseDecision, CloseProgress, ClosePrompt, DocumentFormat,
    DocumentKind, NonWriterFormat, OpenId, OpenResult, Page, Refusal, SaveOutcome, SaveResult,
    TabSnapshot, Workspace, WriterFormat, WriterMode,
};

fn open(w: &mut Workspace, id: &str, title: &str, format: impl Into<DocumentFormat>) -> OpenId {
    match w.open_document(id, title, format) {
        OpenResult::Opened(open) => {
            w.bind_save_target(open, format!("target-{id}"))
                .expect("test save target binds");
            open
        }
        other => panic!("expected opened tab, got {other:?}"),
    }
}

fn new_tab(w: &mut Workspace, id: &str, title: &str, format: impl Into<DocumentFormat>) -> OpenId {
    match w.new_document(id, title, format) {
        OpenResult::Opened(open) => {
            w.bind_save_target(open, format!("target-{id}"))
                .expect("test save target binds");
            open
        }
        other => panic!("expected created tab, got {other:?}"),
    }
}

fn snapshot(w: &Workspace, open: OpenId) -> TabSnapshot {
    w.snapshot(open).expect("tab should exist")
}

fn edit(w: &mut Workspace, open: OpenId) -> nekooffice_docs::Revision {
    w.edit(open).expect("edit accepted")
}

fn prompt_of(progress: CloseProgress) -> ClosePrompt {
    match progress {
        CloseProgress::Prompt(prompt) => prompt,
        other => panic!("expected prompt, got {other:?}"),
    }
}

fn closed(progress: CloseProgress) -> Vec<OpenId> {
    match progress {
        CloseProgress::Done(closed) => closed,
        other => panic!("expected done, got {other:?}"),
    }
}

#[test]
fn single_format_source_derives_kinds_and_never_fabricates_writer_mode() {
    let cases = [
        (
            DocumentFormat::from(WriterFormat::Doc),
            DocumentKind::Document,
            Some(WriterFormat::Doc),
        ),
        (
            DocumentFormat::from(WriterFormat::Md),
            DocumentKind::Note,
            Some(WriterFormat::Md),
        ),
        (
            DocumentFormat::from(WriterFormat::Mdx),
            DocumentKind::Note,
            Some(WriterFormat::Mdx),
        ),
        (
            DocumentFormat::from(WriterFormat::Tex),
            DocumentKind::Tex,
            Some(WriterFormat::Tex),
        ),
        (DocumentFormat::Sheet, DocumentKind::Sheet, None),
        (DocumentFormat::Slide, DocumentKind::Slide, None),
        (DocumentFormat::Pdf, DocumentKind::Pdf, None),
    ];
    for (format, kind, writer_format) in cases {
        assert_eq!(format.kind(), kind, "format {format:?} derives its kind");
        assert_eq!(DocumentKind::from(format), kind);
        assert_eq!(format.writer(), writer_format);
        match writer_format {
            Some(inner) => {
                assert_eq!(WriterFormat::try_from(format), Ok(inner));
                assert_eq!(DocumentKind::from(inner), kind);
            }
            None => {
                assert_eq!(WriterFormat::try_from(format), Err(NonWriterFormat(format)));
                assert_eq!(
                    format.writer().map(WriterFormat::mode),
                    None,
                    "non-Writer formats never fabricate a Writer mode"
                );
            }
        }
        assert_eq!(
            format.allows_new(),
            !matches!(format, DocumentFormat::Pdf),
            "only PDF refuses creation"
        );
    }

    // Original WriterMode semantics and calling style stay intact.
    assert_eq!(WriterFormat::Doc.mode(), WriterMode::Doc);
    assert_eq!(WriterFormat::Md.mode(), WriterMode::Markdown);
    assert_eq!(WriterFormat::Mdx.mode(), WriterMode::Markdown);
    assert_eq!(WriterFormat::Tex.mode(), WriterMode::Latex);
    assert!(DocumentFormat::Sheet.allows_new());
    assert!(DocumentFormat::Slide.allows_new());
    assert!(!DocumentFormat::Pdf.allows_new());
}

#[test]
fn opening_explicit_non_writer_formats_ignores_title_extensions() {
    let mut w = Workspace::new();
    let sheet = open(&mut w, "sheet", "看起来像笔记.md", DocumentFormat::Sheet);
    let slide = open(&mut w, "slide", "report.pdf", DocumentFormat::Slide);
    let pdf = open(&mut w, "pdf", "data.xlsx", DocumentFormat::Pdf);
    let doc = open(&mut w, "doc", "table.xlsx", WriterFormat::Doc);

    let sheet_snap = snapshot(&w, sheet);
    assert_eq!(sheet_snap.format, DocumentFormat::Sheet);
    assert_ne!(sheet_snap.format, WriterFormat::Doc);
    assert_eq!(sheet_snap.format.writer(), None);
    assert_eq!(sheet_snap.kind(), DocumentKind::Sheet);
    assert_eq!(sheet_snap.title, "看起来像笔记.md");

    let slide_snap = snapshot(&w, slide);
    assert_eq!(slide_snap.format, DocumentFormat::Slide);
    assert_eq!(slide_snap.kind(), DocumentKind::Slide);
    assert_eq!(slide_snap.format.writer(), None);

    let pdf_snap = snapshot(&w, pdf);
    assert_eq!(pdf_snap.format, DocumentFormat::Pdf);
    assert_eq!(pdf_snap.kind(), DocumentKind::Pdf);
    assert_eq!(pdf_snap.format.writer(), None);

    let doc_snap = snapshot(&w, doc);
    assert_eq!(
        doc_snap.format,
        WriterFormat::Doc,
        "old WriterFormat comparison stays compatible"
    );
    assert_eq!(doc_snap.format.kind(), DocumentKind::Document);
    assert_eq!(doc_snap.kind(), DocumentKind::Document);
    assert_eq!(doc_snap.format.writer(), Some(WriterFormat::Doc));
    assert_eq!(w.tabs().len(), 4);

    // Dedupe uses the stable identity, not the title's extension.
    match w.open_document("sheet", "renamed.md", DocumentFormat::Sheet) {
        OpenResult::Activated(open) => assert_eq!(open, sheet),
        other => panic!("expected activated, got {other:?}"),
    }
    assert_eq!(snapshot(&w, sheet).title, "renamed.md");
    assert_eq!(snapshot(&w, sheet).kind(), DocumentKind::Sheet);
    assert_eq!(w.tabs().len(), 4);
}

#[test]
fn new_document_allows_sheet_and_slide_but_refuses_pdf() {
    let mut w = Workspace::new();
    let sheet = new_tab(&mut w, "sheet-new", "数据.xlsx", DocumentFormat::Sheet);
    let slide = new_tab(&mut w, "slide-new", "幻灯片", DocumentFormat::Slide);
    let doc = new_tab(&mut w, "doc-new", "未命名.docx", WriterFormat::Doc);

    for (open, format, kind) in [
        (sheet, DocumentFormat::Sheet, DocumentKind::Sheet),
        (slide, DocumentFormat::Slide, DocumentKind::Slide),
        (
            doc,
            DocumentFormat::from(WriterFormat::Doc),
            DocumentKind::Document,
        ),
    ] {
        let snap = snapshot(&w, open);
        assert_eq!(snap.format, format);
        assert_eq!(snap.kind(), kind);
        assert_eq!((snap.revision.get(), snap.saved_revision.get()), (0, 0));
        assert!(!snap.dirty);
    }

    let before = w.tabs();
    let active = w.active();
    assert_eq!(
        w.new_document("pdf-new", "论文.pdf", DocumentFormat::Pdf),
        OpenResult::CreationNotAllowed(DocumentFormat::Pdf)
    );
    assert_eq!(w.tabs(), before, "refused PDF creation adds no tab");
    assert_eq!(w.active(), active);
    assert_eq!(
        w.new_document("sheet-new", "第二个", DocumentFormat::Sheet),
        OpenResult::AlreadyOpen(sheet)
    );

    // PDF is open-only: open_document accepts it, creation still refuses it.
    let pdf = open(&mut w, "pdf-new", "论文.pdf", DocumentFormat::Pdf);
    assert_eq!(snapshot(&w, pdf).format, DocumentFormat::Pdf);
    assert_eq!(snapshot(&w, pdf).kind(), DocumentKind::Pdf);
    assert_eq!(
        w.new_document("pdf-new", "论文.pdf", DocumentFormat::Pdf),
        OpenResult::CreationNotAllowed(DocumentFormat::Pdf)
    );
    assert_eq!(snapshot(&w, pdf).format, DocumentFormat::Pdf);
}

#[test]
fn same_identity_conflict_keeps_format_dirty_ticket_and_active_tab() {
    let mut w = Workspace::new();
    let sheet = open(&mut w, "shared", "表格.xlsx", DocumentFormat::Sheet);
    assert_eq!(edit(&mut w, sheet).get(), 1);
    let ticket = w.begin_save(sheet).expect("dirty sheet starts one save");
    let other = open(&mut w, "other", "笔记.md", WriterFormat::Md);
    assert_eq!(w.active(), ActiveView::Document(other));
    let before = snapshot(&w, sheet);

    match w.open_document("shared", "伪装.docx", WriterFormat::Doc) {
        OpenResult::FormatConflict(open, existing, requested) => {
            assert_eq!(open, sheet);
            assert_eq!(existing, DocumentFormat::Sheet);
            assert_eq!(existing.kind(), DocumentKind::Sheet);
            assert_eq!(existing.writer(), None);
            assert_eq!(requested, DocumentFormat::from(WriterFormat::Doc));
            assert_eq!(requested.writer(), Some(WriterFormat::Doc));
        }
        other => panic!("expected format conflict, got {other:?}"),
    }
    for requested in [
        DocumentFormat::Slide,
        DocumentFormat::Pdf,
        DocumentFormat::from(WriterFormat::Mdx),
    ] {
        match w.open_document("shared", "other", requested) {
            OpenResult::FormatConflict(open, existing, got) => {
                assert_eq!(
                    (open, existing, got),
                    (sheet, DocumentFormat::Sheet, requested)
                );
            }
            other => panic!("expected conflict for {requested:?}, got {other:?}"),
        }
    }
    assert_eq!(
        snapshot(&w, sheet),
        before,
        "conflicts change nothing on the open tab"
    );
    assert_eq!(
        w.active(),
        ActiveView::Document(other),
        "conflict never switches tabs"
    );
    assert_eq!(w.tabs().len(), 2);
    let snap = snapshot(&w, sheet);
    assert_eq!(snap.format, DocumentFormat::Sheet);
    assert_eq!(snap.kind(), DocumentKind::Sheet);
    assert_eq!(snap.format.writer(), None);
    assert!(snap.dirty);
    assert!(snap.saving);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!snapshot(&w, sheet).dirty);

    // Reverse direction: a Writer tab refuses non-Writer formats without
    // changing its source format, revision or dirty flag.
    let mut w2 = Workspace::new();
    let doc = open(&mut w2, "writer", "paper.docx", WriterFormat::Doc);
    edit(&mut w2, doc);
    let before = snapshot(&w2, doc);
    match w2.open_document("writer", "table.xlsx", DocumentFormat::Sheet) {
        OpenResult::FormatConflict(open, existing, requested) => {
            assert_eq!(open, doc);
            assert_eq!(existing, DocumentFormat::from(WriterFormat::Doc));
            assert_eq!(requested, DocumentFormat::Sheet);
            assert_eq!(requested.writer(), None);
        }
        other => panic!("expected format conflict, got {other:?}"),
    }
    assert_eq!(snapshot(&w2, doc), before);
    assert_eq!(snapshot(&w2, doc).kind(), DocumentKind::Document);
    assert!(snapshot(&w2, doc).dirty);

    // Same format reopening still activates and keeps the in-flight ticket.
    let mut w3 = Workspace::new();
    let sheet = open(&mut w3, "s", "s.xlsx", DocumentFormat::Sheet);
    edit(&mut w3, sheet);
    let ticket = w3.begin_save(sheet).expect("ticket");
    match w3.open_document("s", "renamed.xlsx", DocumentFormat::Sheet) {
        OpenResult::Activated(open) => assert_eq!(open, sheet),
        other => panic!("expected activated, got {other:?}"),
    }
    let snap = snapshot(&w3, sheet);
    assert_eq!(snap.title, "renamed.xlsx");
    assert!(snap.saving);
    assert!(snap.dirty);
    assert_eq!(snap.format, DocumentFormat::Sheet);
    assert_eq!(
        w3.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
}

#[test]
fn mixed_tabs_share_switching_ime_and_save_queue() {
    let mut w = Workspace::new();
    let doc = open(&mut w, "doc", "a.md", WriterFormat::Md);
    let sheet = open(&mut w, "sheet", "b.xlsx", DocumentFormat::Sheet);
    let slide = open(&mut w, "slide", "c.pptx", DocumentFormat::Slide);
    let pdf = open(&mut w, "pdf", "d.pdf", DocumentFormat::Pdf);
    assert_eq!(w.active(), ActiveView::Document(pdf));

    w.activate_document(sheet).expect("activate sheet");
    assert_eq!(w.active(), ActiveView::Document(sheet));
    w.show_page(Page::Templates).expect("templates page");
    assert_eq!(
        w.cycle(1),
        Ok(Some(doc)),
        "forward from a page picks the first tab"
    );
    assert_eq!(w.cycle(-1), Ok(Some(pdf)), "backward wraps across kinds");
    assert_eq!(w.cycle(-1), Ok(Some(slide)));

    let token = w.begin_input(slide).expect("composition on slide");
    assert!(snapshot(&w, slide).input_pending);
    assert!(!snapshot(&w, slide).dirty);
    assert_eq!(w.activate_document(pdf), Err(Refusal::InputPending(slide)));
    assert_eq!(w.show_page(Page::Home), Err(Refusal::InputPending(slide)));
    assert_eq!(w.begin_save(slide), Err(Refusal::InputPending(slide)));
    assert_eq!(w.edit(slide), Err(Refusal::InputPending(slide)));
    assert!(matches!(
        w.new_document("late-new", "x", DocumentFormat::Slide),
        OpenResult::InputPending(active) if active == slide
    ));
    assert_eq!(w.tabs().len(), 4);
    assert_eq!(w.commit_input(slide, token).map(|r| r.get()), Ok(1));
    let slide_snap = snapshot(&w, slide);
    assert!(slide_snap.dirty);
    assert_eq!(slide_snap.kind(), DocumentKind::Slide);
    assert_eq!(
        w.commit_input(slide, token),
        Err(Refusal::StaleInput(slide))
    );

    w.activate_document(pdf)
        .expect("pdf becomes reachable after commit");
    assert_eq!(w.active(), ActiveView::Document(pdf));
    w.activate_document(sheet).expect("switch to sheet");

    let failing = w.begin_save(slide).expect("dirty slide starts save");
    assert!(snapshot(&w, slide).saving);
    assert_eq!(
        w.complete_save(failing.clone(), SaveOutcome::Failed).result,
        SaveResult::Failed
    );
    assert!(snapshot(&w, slide).dirty, "failure keeps dirty");
    let retried = w.begin_save(slide).expect("retry after failure");
    assert_ne!(retried.number, failing.number);
    assert_eq!(
        w.complete_save(retried, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!snapshot(&w, slide).dirty);
    assert_eq!(snapshot(&w, slide).saved_revision.get(), 1);

    edit(&mut w, sheet);
    let sheet_ticket = w.begin_save(sheet).expect("sheet save");
    assert_eq!(
        w.complete_save(sheet_ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert_eq!(snapshot(&w, sheet).kind(), DocumentKind::Sheet);
    assert_eq!(snapshot(&w, doc).kind(), DocumentKind::Note);
    assert_eq!(snapshot(&w, pdf).kind(), DocumentKind::Pdf);
}

#[test]
fn mixed_batch_close_respects_order_cancel_and_discard() {
    let mut w = Workspace::new();
    let writer = open(&mut w, "w", "w.md", WriterFormat::Md);
    let sheet = open(&mut w, "s", "s.xlsx", DocumentFormat::Sheet);
    let slide = open(&mut w, "sl", "sl.pptx", DocumentFormat::Slide);
    let pdf = open(&mut w, "p", "p.pdf", DocumentFormat::Pdf);
    edit(&mut w, sheet);
    w.activate_document(writer).expect("back to writer");

    let prompt = prompt_of(w.begin_close_others(writer));
    assert_eq!(prompt.target, sheet);
    assert_eq!(prompt.title, "s.xlsx");
    assert_eq!(prompt.revision, snapshot(&w, sheet).revision);
    match w.answer_close(prompt.token, CloseDecision::Cancel) {
        CloseAnswer::Progress(CloseProgress::Cancelled(closed)) => assert!(closed.is_empty()),
        other => panic!("expected cancel, got {other:?}"),
    }
    assert_eq!(w.tabs().len(), 4);
    assert!(snapshot(&w, sheet).dirty);

    let prompt = prompt_of(w.begin_close_others(writer));
    match w.answer_close(prompt.token, CloseDecision::Discard) {
        CloseAnswer::Progress(CloseProgress::Done(closed)) => {
            assert_eq!(closed, vec![sheet, slide, pdf]);
        }
        other => panic!("expected done, got {other:?}"),
    }
    assert_eq!(w.tabs().len(), 1);
    assert_eq!(w.tabs()[0].open, writer);
    assert_eq!(w.tabs()[0].kind(), DocumentKind::Note);
    assert_eq!(w.active(), ActiveView::Document(writer));

    // Closing an active non-Writer tab follows the shared right-then-left and
    // home-fallback rules.
    let mut mixed = Workspace::new();
    let first = open(&mut mixed, "first", "first", WriterFormat::Tex);
    let second = open(&mut mixed, "second", "second", DocumentFormat::Sheet);
    let third = open(&mut mixed, "third", "third", DocumentFormat::Pdf);
    mixed.activate_document(second).expect("activate sheet");
    assert_eq!(closed(mixed.begin_close(second)), vec![second]);
    assert_eq!(mixed.active(), ActiveView::Document(third));
    assert_eq!(closed(mixed.begin_close(third)), vec![third]);
    assert_eq!(mixed.active(), ActiveView::Document(first));
    assert_eq!(closed(mixed.begin_close(first)), vec![first]);
    assert_eq!(mixed.active(), ActiveView::Page(Page::Home));
}

#[test]
fn reopen_after_close_rejects_late_save_and_input_receipts() {
    let mut w = Workspace::new();
    let sheet = open(&mut w, "data", "data.xlsx", DocumentFormat::Sheet);
    assert_eq!(edit(&mut w, sheet).get(), 1);

    let prompt = prompt_of(w.begin_close(sheet));
    let ticket = match w.answer_close(prompt.token, CloseDecision::Save) {
        CloseAnswer::Progress(CloseProgress::Saving(ticket, target)) => {
            assert_eq!(target, sheet);
            ticket
        }
        other => panic!("expected saving, got {other:?}"),
    };
    let completion = w.complete_save(ticket.clone(), SaveOutcome::Saved);
    assert_eq!(completion.result, SaveResult::Clean);
    assert_eq!(completion.close, Some(CloseProgress::Done(vec![sheet])));
    assert!(w.snapshot(sheet).is_none());

    let reopened = open(&mut w, "data", "data.xlsx", DocumentFormat::Sheet);
    assert_ne!(reopened, sheet, "reopening mints a fresh open identity");
    assert_eq!(edit(&mut w, reopened).get(), 1);
    let late = w.complete_save(ticket, SaveOutcome::Saved);
    assert_eq!(late.result, SaveResult::Stale);
    assert!(late.close.is_none());
    let snap = snapshot(&w, reopened);
    assert!(snap.dirty, "late receipt cannot clean the reopened tab");
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (1, 0));
    assert!(!snap.saving);
    assert_eq!(snap.format, DocumentFormat::Sheet);
    assert_eq!(snap.kind(), DocumentKind::Sheet);

    let saved = w.begin_save(reopened).expect("save reopened sheet");
    assert_eq!(
        w.complete_save(saved, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    let token = w
        .begin_input(reopened)
        .expect("composition on reopened sheet");
    assert!(w.cancel_input(reopened, token));
    assert_eq!(w.begin_close(reopened), CloseProgress::Done(vec![reopened]));
    let slide = open(&mut w, "data", "data.xlsx", DocumentFormat::Slide);
    assert_ne!(slide, reopened);
    assert_eq!(snapshot(&w, slide).kind(), DocumentKind::Slide);
    assert_eq!(
        w.commit_input(slide, token),
        Err(Refusal::StaleInput(slide))
    );
    assert_eq!(
        w.commit_input(reopened, token),
        Err(Refusal::NoSuchTab(reopened))
    );
    assert_eq!(snapshot(&w, slide).revision.get(), 0);
    assert!(!snapshot(&w, slide).dirty);
}
