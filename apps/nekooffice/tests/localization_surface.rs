//! NKO-101/113 Home entry and core Note localization slice: catalog contract
//! and Headless behavior over the existing LocaleSnapshot and Settings flow.

#![cfg(target_os = "linux")]
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageId, RawMessage, RenderError,
};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::LinuxVerifiedRootPort;
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_core::PasteEvent;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "settings_persist/support.rs"]
mod support;
use fake::{FakeSettingsPort, ReadReply, ReadStep, WriteReply, WriteStep};
use support::*;

struct FixedEnglish;

impl SystemLocalePort for FixedEnglish {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![LanguageTag::parse("en").expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_gone(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if !app.screen().matches(selector)? {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector} to disappear"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn editor_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("editor")
        .unwrap_or("")
        .to_owned()
}

fn start_headless(props: AppProps) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(
            props.with_system_locale_port(Arc::new(FixedEnglish)),
        ))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn start_plain() -> Result<Headless, String> {
    start_headless(AppProps::new(StartupPlan::empty(), Arc::new(AbsentProbe)))
}

fn start_with_root(tag: &str) -> Result<(Headless, fake::FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(
        vec![ReadStep::immediate(ReadReply::Absent)],
        vec![WriteStep::immediate(WriteReply::Replaced(fake::baseline(
            2,
        )))],
    );
    let lease = fake.install(seed + 1);
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed);
    let mut app = start_headless(props)?;
    authorize_existing_root(&mut app)?;
    Ok((app, lease))
}

const EXACT: [(&str, [&str; 6]); 10] = [
    (
        "home.new_md",
        [
            "New Markdown (.md)",
            "新建 Markdown（.md）",
            "新建 Markdown（.md）",
            "新しい Markdown（.md）",
            "새 Markdown(.md)",
            "Nuevo Markdown (.md)",
        ],
    ),
    (
        "home.new_mdx",
        [
            "New Markdown (.mdx)",
            "新建 Markdown（.mdx）",
            "新建 Markdown（.mdx）",
            "新しい Markdown（.mdx）",
            "새 Markdown(.mdx)",
            "Nuevo Markdown (.mdx)",
        ],
    ),
    (
        "home.open_disk_file",
        [
            "Open Markdown file…",
            "打开 Markdown 文件…",
            "開啟 Markdown 檔案…",
            "Markdown ファイルを開く…",
            "Markdown 파일 열기…",
            "Abrir archivo Markdown…",
        ],
    ),
    (
        "note.status.clean",
        [
            "No unsaved changes (memory only; not saved)",
            "没有未保存的更改（仅在内存中；未保存）",
            "沒有未儲存的變更（僅在記憶體中；尚未儲存）",
            "未保存の変更はありません（メモリ内のみ。保存されていません）",
            "저장되지 않은 변경 사항 없음(메모리 전용, 저장되지 않음)",
            "Sin cambios sin guardar (solo en memoria; no guardado)",
        ],
    ),
    (
        "note.status.dirty",
        [
            "Unsaved changes — memory only, not saved",
            "未保存的更改——仅在内存中，未保存到文件",
            "未儲存的變更——僅在記憶體中，尚未儲存",
            "未保存の変更があります — メモリ内のみで、保存されていません",
            "저장되지 않은 변경 사항 — 메모리 전용, 저장되지 않음",
            "Cambios sin guardar — solo en memoria, no guardados",
        ],
    ),
    (
        "note.status.clean_saved",
        [
            "No unsaved changes (saved to file).",
            "没有未保存的更改（已保存到文件）。",
            "沒有未儲存的變更（已儲存至檔案）。",
            "未保存の変更はありません（ファイルに保存済み）。",
            "저장되지 않은 변경 사항 없음(파일에 저장됨).",
            "Sin cambios sin guardar (guardado en archivo).",
        ],
    ),
    (
        "note.status.dirty_saved",
        [
            "Unsaved changes — not saved to file.",
            "未保存的更改——尚未保存到文件。",
            "未儲存的變更——尚未儲存至檔案。",
            "未保存の変更があります — ファイルに保存されていません。",
            "저장되지 않은 변경 사항 — 파일에 저장되지 않음.",
            "Cambios sin guardar — no guardados en el archivo.",
        ],
    ),
    (
        "note.status.composing",
        [
            "Composition pending (preedit is not document text)",
            "正在组合输入（预编辑不计入文档文本）",
            "正在組合輸入（預編輯不計入文件文字）",
            "変換入力中（未確定文字は文書テキストではありません）",
            "조합 입력 대기 중(프리편집은 문서 텍스트가 아님)",
            "Composición pendiente (la preedición no es texto del documento)",
        ],
    ),
    (
        "note.status.reconciling",
        [
            "Save result unconfirmed — saving and closing are blocked.",
            "保存结果未确认——保存和关闭已阻止。",
            "儲存結果未確認——儲存與關閉已封鎖。",
            "保存結果が未確認のため、保存と閉じる操作はブロックされています。",
            "저장 결과 미확인 — 저장 및 닫기가 차단됨.",
            "Resultado de guardado sin confirmar: guardar y cerrar están bloqueados.",
        ],
    ),
    (
        "note.tab.close_label",
        [
            "Close #{display} {title}",
            "关闭 #{display} {title}",
            "關閉 #{display} {title}",
            "#{display} {title} を閉じる",
            "#{display} {title} 닫기",
            "Cerrar #{display} {title}",
        ],
    ),
];

fn ten_ids() -> [MessageId; 10] {
    [
        MessageId::HomeNewMd,
        MessageId::HomeNewMdx,
        MessageId::HomeOpenDiskFile,
        MessageId::NoteStatusClean,
        MessageId::NoteStatusDirty,
        MessageId::NoteStatusCleanSaved,
        MessageId::NoteStatusDirtySaved,
        MessageId::NoteStatusComposing,
        MessageId::NoteStatusReconciling,
        MessageId::NoteTabCloseLabel,
    ]
}

#[test]
fn ten_ids_are_complete_exact_noncritical_and_single_interpolation() {
    let set = builtin_catalogs().expect("builtins validate");
    let ids = ten_ids();
    for id in ids {
        assert!(MessageId::ALL.contains(&id));
        assert!(!id.critical(), "{id:?} must be non-critical");
    }
    assert_eq!(
        MessageId::NoteTabCloseLabel.argument_names(),
        &["display", "title"]
    );
    for id in ids {
        if id != MessageId::NoteTabCloseLabel {
            assert!(id.argument_names().is_empty(), "{id:?}");
        }
    }
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    for (index, (key, copies)) in EXACT.iter().enumerate() {
        let id = ids[index];
        assert_eq!(id.key(), *key);
        for (locale_index, locale) in locales.iter().enumerate() {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let message = if id == MessageId::NoteTabCloseLabel {
                Message::with_texts(id, &[("display", "3"), ("title", "T")])
            } else {
                Message::new(id)
            };
            let rendered = resolved.render(&message).unwrap();
            let expected = copies[locale_index]
                .replace("{display}", "3")
                .replace("{title}", "T");
            assert_eq!(rendered, expected, "{locale} {key}");
        }
    }
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    let tricky = "{title} \u{202e} {display}";
    let rendered = en
        .render(&Message::with_texts(
            MessageId::NoteTabCloseLabel,
            &[("display", "7"), ("title", tricky)],
        ))
        .unwrap();
    assert_eq!(rendered, format!("Close #7 {tricky}"));
    assert!(
        en.render(&Message::with_texts(
            MessageId::NoteTabCloseLabel,
            &[("display", "7"), ("title", "T"), ("extra", "x")],
        ))
        .is_err()
    );
}

#[test]
fn missing_noncritical_uses_placeholder_and_bad_placeholders_fail_catalog() {
    let locale = LanguageTag::parse("en").unwrap();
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
        .unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    assert_eq!(
        resolved.render(&Message::new(MessageId::NoteStatusDirty)),
        Ok("[unavailable]".to_owned())
    );
    assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
        diagnostic,
        Diagnostic::MissingMessage {
            id: MessageId::NoteStatusDirty,
            ..
        }
    )));
    let en = builtin_catalogs()
        .unwrap()
        .resolve(&LanguageTag::parse("en").unwrap())
        .unwrap();
    assert_eq!(
        en.render(&Message::new(MessageId::NoteTabCloseLabel)),
        Err(RenderError::Arguments(MessageId::NoteTabCloseLabel))
    );
    assert!(
        Catalog::new(
            locale.clone(),
            1,
            &[RawMessage::plain(
                MessageId::NoteTabCloseLabel,
                "Close {wrong}"
            )]
        )
        .is_err()
    );
    assert!(
        Catalog::new(
            locale,
            1,
            &[RawMessage::plain(
                MessageId::NoteTabCloseLabel,
                "Close {display} {title} {extra}"
            )]
        )
        .is_err()
    );
}

#[test]
fn english_home_selectors_and_focus_ref_are_preserved() -> Result<(), String> {
    let mut app = start_plain()?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-home-new-md"), "New Markdown (.md)");
    assert_eq!(
        view_text(&app, "id:note-home-new-mdx"),
        "New Markdown (.mdx)"
    );
    assert_eq!(
        view_text(&app, "id:note-home-open-disk-file"),
        "Open Markdown file…"
    );
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "No unsaved changes (memory only; not saved)"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-tab-close-1"))?
            .unwrap()
            .name,
        "Close #1 Untitled MD"
    );
    app.press_key("mod+shift+p")?;
    app.wait_for("id:command-palette")?;
    app.type_text("id:command-palette-input", "close")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    app.wait_for_gone("id:command-palette", Duration::from_secs(2))?;
    app.press_key("enter")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 Untitled MD");
    Ok(())
}

#[test]
fn japanese_switch_updates_home_status_and_live_tab_close_without_document_changes()
-> Result<(), String> {
    let (mut app, _lease) = start_with_root("locale-surface-ja")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.paste("id:note-editor", &PasteEvent::new("body"))?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    app.paste(
        "id:note-rename-input",
        &PasteEvent::new("note {x} \u{202e}"),
    )?;
    app.press("id:note-rename-confirm")?;
    app.wait_for("id:note-editor")?;
    let revision = view_text(&app, "id:note-revision");
    let body = editor_text(&app);
    let undo_enabled = app.screen().enabled("id:note-undo")?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 note {x} \\u{202E} •");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-tab-close-1"))?
            .unwrap()
            .name,
        "Close #1 note {x} \\u{202E}"
    );
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    app.press("id:settings-language-ja")?;
    wait_text(&mut app, "id:settings-title", "設定")?;
    app.press("id:settings-close")?;
    wait_gone(&mut app, "id:settings-panel")?;
    assert_eq!(
        view_text(&app, "id:note-home-new-md"),
        "新しい Markdown（.md）"
    );
    assert_eq!(
        view_text(&app, "id:note-home-new-mdx"),
        "新しい Markdown（.mdx）"
    );
    assert_eq!(
        view_text(&app, "id:note-home-open-disk-file"),
        "Markdown ファイルを開く…"
    );
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "未保存の変更があります — メモリ内のみで、保存されていません"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-tab-close-1"))?
            .unwrap()
            .name,
        "#1 note {x} \\u{202E} を閉じる"
    );
    assert_eq!(editor_text(&app), body);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 note {x} \\u{202E} •");
    assert_eq!(app.screen().count("id:note-tab-1")?, 1);
    assert_eq!(app.screen().enabled("id:note-undo")?, undo_enabled);
    Ok(())
}

#[test]
fn composing_status_uses_current_locale_without_changing_composition_or_revision()
-> Result<(), String> {
    let (mut app, _lease) = start_with_root("locale-surface-composing")?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    app.press("id:settings-language-ja")?;
    wait_text(&mut app, "id:settings-title", "設定")?;
    app.press("id:settings-close")?;
    wait_gone(&mut app, "id:settings-panel")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "変換入力中（未確定文字は文書テキストではありません）"
    );
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.compose("id:note-editor", "")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "未保存の変更はありません（メモリ内のみ。保存されていません）"
    );
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    Ok(())
}

const CLOSE_PROMPT_EXACT: [(&str, [&str; 6]); 6] = [
    (
        "note.close.tab_title",
        [
            "Close #{display} {title}? Unsaved changes will be lost when this tab closes.",
            "关闭 #{display} {title}？此标签页关闭后未保存的更改将丢失。",
            "關閉 #{display} {title}？此分頁關閉後未儲存的變更將會遺失。",
            "#{display} {title} を閉じますか？このタブを閉じると、未保存の変更は失われます。",
            "#{display} {title}을(를) 닫을까요? 이 탭을 닫으면 저장되지 않은 변경 사항이 사라집니다.",
            "¿Cerrar #{display} {title}? Los cambios sin guardar se perderán al cerrar esta pestaña.",
        ],
    ),
    (
        "note.close.window_title",
        [
            "Close window with unsaved changes in #{display} {title}?",
            "关闭窗口？#{display} {title} 有未保存的更改。",
            "關閉視窗？#{display} {title} 有未儲存的變更。",
            "#{display} {title} に未保存の変更があります。ウィンドウを閉じますか？",
            "#{display} {title}에 저장되지 않은 변경 사항이 있습니다. 창을 닫을까요?",
            "¿Cerrar la ventana con cambios sin guardar en #{display} {title}?",
        ],
    ),
    (
        "note.close.save_disabled",
        [
            "Save (disabled)",
            "保存（不可用）",
            "儲存（無法使用）",
            "保存（使用不可）",
            "저장(사용 안 함)",
            "Guardar (desactivado)",
        ],
    ),
    (
        "note.close.save_copy",
        [
            "Save a copy…",
            "另存为副本…",
            "另存為副本…",
            "コピーを保存…",
            "사본 저장…",
            "Guardar una copia…",
        ],
    ),
    (
        "note.close.discard",
        [
            "Discard",
            "放弃更改",
            "捨棄變更",
            "変更を破棄",
            "변경 사항 버리기",
            "Descartar",
        ],
    ),
    (
        "note.close.cancel",
        ["Cancel", "取消", "取消", "キャンセル", "취소", "Cancelar"],
    ),
];

#[test]
fn close_prompt_ids_are_exact_typed_and_critical_titles() {
    let set = builtin_catalogs().expect("builtins validate");
    let ids = [
        MessageId::NoteCloseTabTitle,
        MessageId::NoteCloseWindowTitle,
        MessageId::NoteCloseSaveDisabled,
        MessageId::NoteCloseSaveCopy,
        MessageId::NoteCloseDiscard,
        MessageId::NoteCloseCancel,
    ];
    assert!(MessageId::NoteCloseTabTitle.critical());
    assert!(MessageId::NoteCloseWindowTitle.critical());
    for id in ids[2..].iter().copied() {
        assert!(!id.critical(), "{id:?}");
        assert!(id.argument_names().is_empty(), "{id:?}");
    }
    for id in ids[..2].iter().copied() {
        assert_eq!(id.argument_names(), &["display", "title"]);
    }
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    for (index, (key, copies)) in CLOSE_PROMPT_EXACT.iter().enumerate() {
        let id = ids[index];
        assert_eq!(id.key(), *key);
        for (locale_index, locale) in locales.iter().enumerate() {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let message = if id.argument_names().is_empty() {
                Message::new(id)
            } else {
                Message::with_texts(id, &[("display", "4"), ("title", "T")])
            };
            let expected = copies[locale_index]
                .replace("{display}", "4")
                .replace("{title}", "T");
            assert_eq!(
                resolved.render(&message).unwrap(),
                expected,
                "{locale} {key}"
            );
        }
    }
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    let tricky = "{display} {title} \u{202e}";
    let rendered = en
        .render(&Message::with_texts(
            MessageId::NoteCloseTabTitle,
            &[("display", "9"), ("title", tricky)],
        ))
        .unwrap();
    assert_eq!(
        rendered,
        format!("Close #9 {tricky}? Unsaved changes will be lost when this tab closes.")
    );
    assert!(
        en.render(&Message {
            id: MessageId::NoteCloseWindowTitle,
            args: vec![
                ("display", nekooffice_localization::MessageArg::Count(4)),
                (
                    "title",
                    nekooffice_localization::MessageArg::Text("T".to_owned())
                ),
            ],
        })
        .is_err()
    );
    assert!(
        en.render(&Message::with_texts(
            MessageId::NoteCloseWindowTitle,
            &[("display", "4"), ("title", "T"), ("extra", "x")],
        ))
        .is_err()
    );
    assert!(
        en.render(&Message::with_texts(
            MessageId::NoteCloseWindowTitle,
            &[("display", "4"), ("wrong", "T")],
        ))
        .is_err()
    );
}
