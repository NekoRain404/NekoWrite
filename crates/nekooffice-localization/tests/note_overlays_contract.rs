use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageArg, MessageId, PluralBranch,
    PluralCategory, RawMessage, RenderError,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"note.search.label|Search open Markdown tabs|搜索已打开的 Markdown 标签页|搜尋已開啟的 Markdown 分頁|開いている Markdown タブを検索|열린 Markdown 탭 검색|Buscar en pestañas de Markdown abiertas
note.search.placeholder|Search open Markdown tabs|搜索已打开的 Markdown 标签页|搜尋已開啟的 Markdown 分頁|開いている Markdown タブを検索|열린 Markdown 탭 검색|Buscar en pestañas de Markdown abiertas
note.search.clear|Clear|清除|清除|クリア|지우기|Limpiar
note.search.no_tabs|No Markdown tabs are open.|没有打开的 Markdown 标签页。|沒有開啟的 Markdown 分頁。|開いている Markdown タブはありません。|열린 Markdown 탭이 없습니다.|No hay pestañas de Markdown abiertas.
note.search.empty_query|Type to search open Markdown tabs.|输入内容以搜索已打开的 Markdown 标签页。|輸入內容以搜尋已開啟的 Markdown 分頁。|入力して開いている Markdown タブを検索します。|입력하여 열린 Markdown 탭을 검색하세요.|Escribe para buscar en las pestañas de Markdown abiertas.
note.search.no_results|No matches in open Markdown tabs.|已打开的 Markdown 标签页中没有匹配项。|已開啟的 Markdown 分頁中沒有符合項目。|開いている Markdown タブに一致する項目はありません。|열린 Markdown 탭에서 일치하는 항목이 없습니다.|No hay coincidencias en las pestañas de Markdown abiertas.
note.search.truncated|Showing first 100 of 120 matches.|共 120 个匹配，仅显示前 100 个。|共 120 個符合，僅顯示前 100 個。|一致する 120 件のうち、最初の 100 件を表示しています。|일치하는 항목 120개 중 처음 100개만 표시합니다.|Mostrando las primeras 100 de 120 coincidencias.
note.search.position.title|Title|标题|標題|タイトル|제목|Título
note.search.position.line|Line 2|第 2 行|第 2 行|2 行目|2번째 줄|Línea 2
note.search.result.accessible|#1 alpha.md; Line 1; first needle|#1 alpha.md；Line 1；first needle|#1 alpha.md；Line 1；first needle|#1 alpha.md；Line 1；first needle|#1 alpha.md; Line 1; first needle|#1 alpha.md; Line 1; first needle
note.palette.label|Command palette|命令面板|命令面板|コマンドパレット|명령 팔레트|Paleta de comandos
note.palette.input_label|Type a command|输入命令|輸入命令|コマンドを入力|명령 입력|Escribe un comando
note.palette.placeholder|Type a command|输入命令|輸入命令|コマンドを入力|명령 입력|Escribe un comando
note.palette.no_commands|No commands are available right now.|当前没有可用的命令。|目前沒有可用的命令。|現在使用できるコマンドはありません。|지금 사용할 수 있는 명령이 없습니다.|No hay comandos disponibles en este momento.
note.palette.no_matches|No matching commands.|没有匹配的命令。|沒有符合的命令。|一致するコマンドはありません。|일치하는 명령이 없습니다.|No hay comandos coincidentes.
note.palette.stale|That command is not available now.|该命令当前不可用。|該命令目前無法使用。|そのコマンドは現在使用できません。|해당 명령은 지금 사용할 수 없습니다.|Ese comando no está disponible ahora.
note.command.new_md|New Markdown (.md)|新建 Markdown（.md）|新建 Markdown（.md）|新しい Markdown（.md）|새 Markdown(.md)|Nuevo Markdown (.md)
note.command.save|Save|保存|儲存|保存|저장|Guardar
note.command.close_tab|Close tab|关闭标签页|關閉分頁|タブを閉じる|탭 닫기|Cerrar pestaña
note.command.search_tabs|Search open Markdown tabs|搜索已打开的 Markdown 标签页|搜尋已開啟的 Markdown 分頁|開いている Markdown タブを検索|열린 Markdown 탭 검색|Buscar en pestañas de Markdown abiertas"#;

fn id_for_key(key: &str) -> MessageId {
    MessageId::ALL
        .iter()
        .copied()
        .find(|id| id.key() == key)
        .unwrap_or_else(|| panic!("missing key {key}"))
}

fn resolved(locale: &str) -> nekooffice_localization::ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins validate")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve locale")
}

fn plain_row_message(key: &str) -> Message {
    match key {
        "note.search.truncated" => {
            Message::with_texts(id_for_key(key), &[("limit", "100"), ("total", "120")])
        }
        "note.search.position.line" => Message::with_text(id_for_key(key), "line", "2"),
        "note.search.result.accessible" => Message::with_texts(
            id_for_key(key),
            &[
                ("display", "1"),
                ("title", "alpha.md"),
                ("position", "Line 1"),
                ("snippet", "first needle"),
            ],
        ),
        _ => Message::new(id_for_key(key)),
    }
}

#[test]
fn note_overlay_plain_copy_is_exact_in_six_locales() {
    let mut rows = 0;
    for row in TABLE.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
        assert!(!id.critical(), "{:?} must be non-critical", id);
        let expected_args: &[&str] = match cells[0] {
            "note.search.truncated" => &["limit", "total"],
            "note.search.position.line" => &["line"],
            "note.search.result.accessible" => &["display", "title", "position", "snippet"],
            _ => &[],
        };
        assert_eq!(id.argument_names(), expected_args, "{}", cells[0]);
        assert!(!id.plural(), "{}", cells[0]);
        let message = plain_row_message(cells[0]);
        for (locale, copy) in LOCALES.iter().zip(&cells[1..]) {
            assert_eq!(
                resolved(locale).render(&message).expect("render copy"),
                *copy,
                "{} in {locale}",
                cells[0]
            );
        }
        rows += 1;
    }
    assert_eq!(rows, 20);
}

#[test]
fn note_search_count_plural_copy_is_exact_in_six_locales() {
    let id = MessageId::NoteSearchCount;
    assert_eq!(id.key(), "note.search.count");
    assert_eq!(id.argument_names(), &["count"]);
    assert!(id.plural());
    assert!(!id.critical());
    let cases: [(&str, &str, &str, &str); 6] = [
        ("en", "1 match", "2 matches", "1000000 matches"),
        ("zh-CN", "1 个匹配", "2 个匹配", "1000000 个匹配"),
        ("zh-TW", "1 個符合", "2 個符合", "1000000 個符合"),
        ("ja", "1 件の一致", "2 件の一致", "1000000 件の一致"),
        ("ko", "1개 일치", "2개 일치", "1000000개 일치"),
        (
            "es",
            "1 coincidencia",
            "2 coincidencias",
            "1000000 coincidencias",
        ),
    ];
    for (locale, one, two, million) in cases {
        let resolved = resolved(locale);
        assert_eq!(
            resolved.render(&Message::count(id, 1)).unwrap(),
            one,
            "{locale} one"
        );
        assert_eq!(
            resolved.render(&Message::count(id, 2)).unwrap(),
            two,
            "{locale} two"
        );
        assert_eq!(
            resolved.render(&Message::count(id, 100)).unwrap(),
            two.replace('2', "100"),
            "{locale} hundred"
        );
        assert_eq!(
            resolved.render(&Message::count(id, 1_000_000)).unwrap(),
            million,
            "{locale} many"
        );
    }
}

const ES_DISTINCT: [PluralBranch; 3] = [
    PluralBranch::new(PluralCategory::One, "{count} one"),
    PluralBranch::new(PluralCategory::Many, "{count} many"),
    PluralBranch::new(PluralCategory::Other, "{count} other"),
];

#[test]
fn spanish_many_dispatch_is_proven_with_a_distinct_test_catalog() {
    let locale = LanguageTag::parse("es").unwrap();
    let catalog = Catalog::new(
        locale.clone(),
        1,
        &[RawMessage::plural(MessageId::NoteSearchCount, &ES_DISTINCT)],
    )
    .expect("synthetic catalog");
    let set = CatalogSet::from_catalogs(vec![catalog]).expect("set");
    let resolved = set.resolve(&locale).expect("resolve");
    assert_eq!(
        resolved
            .render(&Message::count(MessageId::NoteSearchCount, 1))
            .unwrap(),
        "1 one"
    );
    assert_eq!(
        resolved
            .render(&Message::count(MessageId::NoteSearchCount, 2))
            .unwrap(),
        "2 other"
    );
    assert_eq!(
        resolved
            .render(&Message::count(MessageId::NoteSearchCount, 1_000_000))
            .unwrap(),
        "1000000 many"
    );
}

fn critical_only_entries_except_close() -> Vec<RawMessage> {
    MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical() && *id != MessageId::Close)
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
        .collect()
}

fn en_snapshot_with(entries: &[RawMessage]) -> nekooffice_localization::ResolvedCatalog {
    let locale = LanguageTag::parse("en").unwrap();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, entries).unwrap()]).unwrap();
    set.resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap()
}

fn message_for_missing_check(id: MessageId) -> Message {
    if id.plural() {
        return Message::count(id, 1);
    }
    match id.argument_names() {
        [] => Message::new(id),
        ["count"] => Message::with_text(id, "count", "1"),
        ["limit", "total"] => Message::with_texts(id, &[("limit", "100"), ("total", "120")]),
        ["line"] => Message::with_text(id, "line", "2"),
        ["display", "title", "position", "snippet"] => Message::with_texts(
            id,
            &[
                ("display", "1"),
                ("title", "alpha.md"),
                ("position", "Line 1"),
                ("snippet", "first needle"),
            ],
        ),
        names => Message::with_texts(
            id,
            &names.iter().map(|name| (*name, "x")).collect::<Vec<_>>(),
        ),
    }
}

#[test]
fn missing_noncritical_note_overlay_ids_show_unavailable_and_close_stays_critical() {
    let entries = critical_only_entries_except_close();
    let resolved = en_snapshot_with(&entries);
    let mut count = 0;
    for id in MessageId::ALL.iter().copied().filter(|id| {
        id.key().starts_with("note.search.")
            || id.key().starts_with("note.palette.")
            || id.key().starts_with("note.command.")
    }) {
        assert!(!id.critical(), "{id:?}");
        assert_eq!(
            resolved.render(&message_for_missing_check(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
        assert!(
            resolved.diagnostics().iter().any(|diagnostic| matches!(
                diagnostic,
                Diagnostic::MissingMessage { id: missing, .. } if *missing == id
            )),
            "{id:?} must report MissingMessage"
        );
        count += 1;
    }
    assert_eq!(count, 21);
    assert!(MessageId::Close.critical());
    assert_eq!(
        resolved.render(&Message::new(MessageId::Close)),
        Err(RenderError::MissingCritical(MessageId::Close))
    );
    assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
        diagnostic,
        Diagnostic::MissingMessage {
            id: MessageId::Close,
            ..
        }
    )));
}

#[test]
fn argument_types_are_checked_for_note_overlay_messages() {
    let resolved = resolved("en");
    assert_eq!(
        resolved.render(&Message {
            id: MessageId::NoteSearchCount,
            args: vec![("count", MessageArg::Text("2".to_owned()))],
        }),
        Err(RenderError::Arguments(MessageId::NoteSearchCount))
    );
    assert_eq!(
        resolved.render(&Message {
            id: MessageId::NoteSearchTruncated,
            args: vec![
                ("limit", MessageArg::Count(100)),
                ("total", MessageArg::Text("120".to_owned())),
            ],
        }),
        Err(RenderError::Arguments(MessageId::NoteSearchTruncated))
    );
    assert_eq!(
        resolved.render(&Message {
            id: MessageId::NoteSearchPositionLine,
            args: vec![("line", MessageArg::Count(2))],
        }),
        Err(RenderError::Arguments(MessageId::NoteSearchPositionLine))
    );
}
