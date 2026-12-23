//! Document identity, writer format, page tabs and cycle tests (NKO-102).

use nekooffice_docs::{
    ActiveView, CloseProgress, DocumentId, OpenId, OpenResult, Page, Refusal, Revision,
    SaveOutcome, SaveResult, TabSnapshot, Workspace, WriterFormat, WriterMode,
};

fn open_with(w: &mut Workspace, id: &str, title: &str, format: WriterFormat) -> OpenId {
    match w.open_document(id, title, format) {
        OpenResult::Opened(open) => {
            w.bind_save_target(open, format!("target-{id}"))
                .expect("test save target binds");
            open
        }
        other => panic!("expected opened tab, got {other:?}"),
    }
}

fn open_doc(w: &mut Workspace, id: &str) -> OpenId {
    open_with(w, id, id, WriterFormat::Doc)
}

fn edit(w: &mut Workspace, open: OpenId) -> Revision {
    match w.edit(open) {
        Ok(revision) => revision,
        Err(error) => panic!("edit refused: {error:?}"),
    }
}

fn snapshot(w: &Workspace, open: OpenId) -> TabSnapshot {
    w.snapshot(open).expect("tab should exist")
}

fn closed(progress: CloseProgress) -> Vec<OpenId> {
    match progress {
        CloseProgress::Done(closed) => closed,
        other => panic!("expected done, got {other:?}"),
    }
}

#[test]
fn open_dedupes_by_document_identity_not_title_or_format() {
    let mut w = Workspace::new();
    let first = open_with(&mut w, "doc-1", "方案.docx", WriterFormat::Doc);
    assert_eq!(edit(&mut w, first).get(), 1);

    match w.open_document("doc-1", "改名后的方案.docx", WriterFormat::Doc) {
        OpenResult::Activated(open) => assert_eq!(open, first),
        other => panic!("expected activated, got {other:?}"),
    }
    assert_eq!(w.tabs().len(), 1);
    assert_eq!(snapshot(&w, first).title, "改名后的方案.docx");
    assert_eq!(snapshot(&w, first).revision.get(), 1);

    let other = open_with(&mut w, "doc-2", "改名后的方案.docx", WriterFormat::Doc);
    assert_ne!(
        other, first,
        "same title with a different document id is a new tab"
    );
    assert_eq!(w.tabs().len(), 2);
    assert_eq!(w.active(), ActiveView::Document(other));

    match w.open_document("doc-1", "方案.docx", WriterFormat::Doc) {
        OpenResult::Activated(open) => assert_eq!(open, first),
        other => panic!("expected activated, got {other:?}"),
    }
    assert_eq!(w.tabs().len(), 2);
    assert_eq!(w.active(), ActiveView::Document(first));
}

#[test]
fn format_conflict_never_overwrites_the_open_session() {
    let mut w = Workspace::new();
    let md = open_with(&mut w, "note", "笔记.md", WriterFormat::Md);
    edit(&mut w, md);
    let tex = open_with(&mut w, "tex", "论文.tex", WriterFormat::Tex);
    match w.open_document("note", "笔记.mdx", WriterFormat::Mdx) {
        OpenResult::FormatConflict(open, existing, requested) => {
            assert_eq!(open, md);
            assert_eq!(existing, WriterFormat::Md);
            assert_eq!(requested, WriterFormat::Mdx);
        }
        other => panic!("expected conflict, got {other:?}"),
    }
    let snap = snapshot(&w, md);
    assert_eq!(snap.format, WriterFormat::Md);
    assert_eq!(snap.revision.get(), 1);
    assert!(snap.dirty);
    assert_eq!(
        w.active(),
        ActiveView::Document(tex),
        "conflict does not switch tabs"
    );
    assert_eq!(WriterFormat::Md.mode(), WriterFormat::Mdx.mode());
    assert_eq!(WriterFormat::Md.mode(), WriterMode::Markdown);
    assert_eq!(WriterFormat::Doc.mode(), WriterMode::Doc);
    assert_eq!(WriterFormat::Tex.mode(), WriterMode::Latex);
    assert!(matches!(
        w.open_document("note", "笔记.docx", WriterFormat::Doc),
        OpenResult::FormatConflict(..)
    ));
}

#[test]
fn new_document_is_separate_and_rejects_a_reused_identity() {
    let mut w = Workspace::new();
    let created = match w.new_document("scratch", "未命名.tex", WriterFormat::Tex) {
        OpenResult::Opened(open) => open,
        other => panic!("expected opened tab, got {other:?}"),
    };
    let snap = snapshot(&w, created);
    assert_eq!((snap.revision.get(), snap.saved_revision.get()), (0, 0));
    assert!(!snap.dirty);

    match w.new_document("scratch", "第二个.tex", WriterFormat::Tex) {
        OpenResult::AlreadyOpen(open) => assert_eq!(open, created),
        other => panic!("expected already-open, got {other:?}"),
    }
    assert_eq!(w.tabs().len(), 1);
    match w.open_document("scratch", "未命名.tex", WriterFormat::Tex) {
        OpenResult::Activated(open) => assert_eq!(open, created),
        other => panic!("expected activated, got {other:?}"),
    }
}

#[test]
fn rename_keeps_stable_identity_ticket_and_revision() {
    let mut w = Workspace::new();
    let open = open_doc(&mut w, "doc");
    edit(&mut w, open);
    let ticket = w.begin_save(open).expect("dirty tab can start a save");
    assert!(w.rename_document(&DocumentId::new("doc"), "新名字.docx"));
    assert!(!w.rename_document(&DocumentId::new("missing"), "x"));
    let snap = snapshot(&w, open);
    assert_eq!(snap.open, open);
    assert_eq!(snap.title, "新名字.docx");
    assert_eq!(snap.revision.get(), 1);
    assert!(snap.saving);
    assert_eq!(
        w.complete_save(ticket, SaveOutcome::Saved).result,
        SaveResult::Clean
    );
    assert!(!snapshot(&w, open).dirty);
    assert_eq!(w.active(), ActiveView::Document(open));
}

#[test]
fn page_tabs_keep_documents_and_cycle_wraps_both_ways() {
    let mut w = Workspace::new();
    assert_eq!(w.cycle(1), Ok(None));
    assert_eq!(w.cycle(-1), Ok(None));
    assert_eq!(w.active(), ActiveView::Page(Page::Home));
    let a = open_doc(&mut w, "a");
    let b = open_doc(&mut w, "b");
    let c = open_doc(&mut w, "c");
    w.show_page(Page::Templates).expect("templates page");
    assert_eq!(w.active(), ActiveView::Page(Page::Templates));
    assert_eq!(
        w.tabs().len(),
        3,
        "home/templates never close document tabs"
    );
    assert_eq!(
        w.cycle(-1),
        Ok(Some(c)),
        "backward from a page picks the last tab"
    );
    assert_eq!(w.cycle(1), Ok(Some(a)), "forward wraps to the first tab");
    assert_eq!(w.cycle(1), Ok(Some(b)));
    assert_eq!(w.cycle(-1), Ok(Some(a)));
    w.show_page(Page::Home).expect("home page");
    assert_eq!(w.cycle(1), Ok(Some(a)));
    w.activate_document(b).expect("activate b");
    assert_eq!(w.active(), ActiveView::Document(b));

    let stale = open_doc(&mut w, "gone");
    assert_eq!(closed(w.begin_close(stale)), vec![stale]);
    assert_eq!(w.activate_document(stale), Err(Refusal::NoSuchTab(stale)));

    let mut single = Workspace::new();
    let only = open_doc(&mut single, "only");
    assert_eq!(single.cycle(1), Ok(Some(only)));
    assert_eq!(single.cycle(-1), Ok(Some(only)));
    assert_eq!(single.cycle(0), Ok(Some(only)));

    let mut empty = Workspace::new();
    empty.show_page(Page::Templates).expect("templates page");
    assert_eq!(empty.cycle(1), Ok(None));
    assert_eq!(empty.active(), ActiveView::Page(Page::Templates));
}
