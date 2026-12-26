use std::sync::Arc;

use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, Message, MessageId, RawMessage,
};
use nekooffice_writer::{DocFileFormat, WriterPreview};
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use crate::note::writer_copy::WriterCopyPhase;
use crate::note::writer_open::OpenedWriter;
use crate::note::{NoteUi, document_panel, home_section, tab_strip};
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};

use super::support::text;
use super::support::*;

fn open_writer_direct(note: &NoteUi) {
    note.session
        .with(|session| {
            session.open_writer_preview(OpenedWriter {
                title: "Report.docx".to_owned(),
                leaf: "Report.docx".to_owned(),
                format: DocFileFormat::Docx,
                preview: WriterPreview {
                    text: "Preview body".to_owned(),
                    truncated: false,
                },
                original: Arc::from(b"original".as_slice()),
            })
        })
        .expect("open writer");
    note.sync();
}

const LOCALES: [(&str, &str, &str); 6] = [
    ("en", "Read-only text preview", "Save a copy…"),
    ("zh-CN", "只读纯文本预览", "另存副本…"),
    ("zh-TW", "唯讀純文字預覽", "另存副本…"),
    ("ja", "読み取り専用のテキストプレビュー", "コピーを保存…"),
    ("ko", "읽기 전용 텍스트 미리보기", "복사본 저장…"),
    (
        "es",
        "Vista previa de texto de solo lectura",
        "Guardar una copia…",
    ),
];

const COPY_PHASES: [(&str, &str, &str); 6] = [
    ("en", "Waiting for a save location…", "Saving a copy…"),
    ("zh-CN", "等待选择保存位置…", "正在保存副本…"),
    ("zh-TW", "等待選擇儲存位置…", "正在儲存副本…"),
    (
        "ja",
        "保存先の選択を待っています…",
        "コピーを保存しています…",
    ),
    ("ko", "저장 위치를 기다리는 중…", "복사본을 저장하는 중…"),
    (
        "es",
        "Esperando una ubicación de guardado…",
        "Guardando una copia…",
    ),
];

fn copy_phase_note(tag: &'static str, running: bool) -> NoteUi {
    let note = make_note_locale(default_ports(), tag);
    open_writer_direct(&note);
    let captured = note
        .session
        .with(|session| session.capture_active_writer_copy())
        .expect("capture");
    note.open_ticket.set(1);
    let ui = note.writer_copy.with(|ui| *ui);
    ui.start_dialog(1, captured);
    if running {
        ui.phase.set(WriterCopyPhase::WorkerRunning);
    }
    note
}

#[test]
fn writer_copy_pending_and_running_render_in_six_locales() -> Result<(), String> {
    for (tag, pending, running) in COPY_PHASES {
        let mut app = start_writer_app_sized(default_ports(), 420.0, 640.0, move |_| {
            copy_phase_note(tag, false)
        })?;
        wait_present(&mut app, "id:writer-preview-panel")?;
        wait_text(&mut app, "id:writer-copy-pending", pending)?;
        assert!(!present(&app, "id:writer-copy-running")?);
        drop(app);

        let mut running_app = start_writer_app_sized(default_ports(), 420.0, 640.0, move |_| {
            copy_phase_note(tag, true)
        })?;
        wait_present(&mut running_app, "id:writer-preview-panel")?;
        wait_text(&mut running_app, "id:writer-copy-running", running)?;
        assert!(!present(&running_app, "id:writer-copy-pending")?);
    }
    Ok(())
}

#[test]
fn writer_copy_and_preview_six_locales_at_420_and_960_fit() -> Result<(), String> {
    for (tag, badge, copy) in LOCALES {
        for (width, height) in [(420.0, 640.0), (960.0, 640.0)] {
            let mut app = start_writer_app_sized(default_ports(), width, height, move |_| {
                let note = make_note_locale(default_ports(), tag);
                open_writer_direct(&note);
                note
            })?;
            wait_present(&mut app, "id:writer-preview-panel")?;
            assert_eq!(
                text(&app, "id:writer-preview-badge"),
                badge,
                "{tag} {width}"
            );
            assert_eq!(text(&app, "id:writer-copy"), copy, "{tag} {width}");
            assert_eq!(text(&app, "id:writer-preview-format"), "DOCX");
            assert_eq!(text(&app, "id:writer-preview-title"), "Report.docx");
            assert_eq!(text(&app, "id:writer-preview-text"), "Preview body");
            assert!(present(&app, "id:writer-copy")?);
            assert!(enabled(&app, "id:writer-copy")?);
            assert!(!present(&app, "id:note-open-pending")?);
            assert!(!present(&app, "id:note-open-error")?);
            let expected_notice = text_for(
                &locale_snapshot(tag),
                Message::new(MessageId::WriterPreviewNotice),
            );
            assert_eq!(text(&app, "id:writer-preview-notice"), expected_notice);
        }
    }
    Ok(())
}

#[component]
fn LiveLocaleWriterProbe() -> impl IntoElement {
    let note = make_note(default_ports(), 0);
    open_writer_direct(&note);
    let action = note;
    nsh_core::element::desktop::window()
        .id("writer-live-locale")
        .title("Writer live locale probe")
        .content(move || {
            view()
                .flex_col()
                .child(
                    nsh_base::button()
                        .test_id("writer-locale-switch")
                        .on_press(move || {
                            action.locale_snapshot.set(locale_snapshot("ja"));
                        })
                        .child("switch"),
                )
                .child(tab_strip(note))
                .child(when(
                    move || note.is_page(nekooffice_docs::Page::Home),
                    move || home_section(note),
                ))
                .child(when(
                    move || note.has_active_document(),
                    move || document_panel(note),
                ))
        })
}

#[test]
fn live_locale_switch_updates_writer_preview_and_copy_copy() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<LiveLocaleWriterProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    wait_text(
        &mut app,
        "id:writer-preview-badge",
        "Read-only text preview",
    )?;
    assert_eq!(text(&app, "id:writer-copy"), "Save a copy…");
    app.press("id:writer-locale-switch")?;
    wait_text(
        &mut app,
        "id:writer-preview-badge",
        "読み取り専用のテキストプレビュー",
    )?;
    wait_text(&mut app, "id:writer-copy", "コピーを保存…")?;
    assert_eq!(text(&app, "id:writer-preview-text"), "Preview body");
    Ok(())
}

fn critical_only_snapshot() -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").expect("en");
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale.clone(), 1, &entries).unwrap()])
        .expect("catalog set");
    let resolved = set.resolve_system_candidates(&[locale]).expect("resolve");
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        LocalePreference::System,
        resolved,
    )
}

#[test]
fn writer_preview_renders_placeholders_when_noncritical_catalog_is_missing() -> Result<(), String> {
    let mut app = start_writer_app(default_ports(), |note| {
        note.locale_snapshot.set(critical_only_snapshot());
        open_writer_direct(&note);
        note
    })?;
    wait_present(&mut app, "id:writer-preview-panel")?;
    assert_eq!(text(&app, "id:writer-preview-badge"), "[unavailable]");
    assert_eq!(text(&app, "id:writer-copy"), "[unavailable]");
    assert_eq!(text(&app, "id:writer-preview-text"), "Preview body");
    assert!(present(&app, "id:writer-preview-panel")?);
    Ok(())
}
