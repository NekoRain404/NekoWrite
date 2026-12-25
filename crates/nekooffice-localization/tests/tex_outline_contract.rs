use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

#[test]
fn tex_outline_copy_is_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let table = "\
tex.outline.toggle|Outline|大纲|大綱|アウトライン|개요|Esquema\n\
tex.outline.empty|No section or include commands found.|未找到章节或包含命令。|找不到章節或包含命令。|セクションまたはインクルードのコマンドが見つかりません。|섹션 또는 포함 명령을 찾을 수 없습니다.|No se encontraron comandos de sección o inclusión.\n\
tex.outline.truncated|More structure entries were omitted.|已省略更多结构条目。|已省略更多結構項目。|一部の構成項目を省略しました。|일부 구조 항목을 생략했습니다.|Se omitieron más entradas de estructura.";
    let mut count = 0;
    for row in table.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = MessageId::ALL
            .iter()
            .copied()
            .find(|id| id.key() == cells[0])
            .unwrap_or_else(|| panic!("missing key {}", cells[0]));
        assert!(!id.critical(), "{id:?} must be non-critical");
        assert!(id.argument_names().is_empty(), "{id:?} takes no arguments");
        for (locale, copy) in locales.iter().zip(&cells[1..]) {
            let resolved = set
                .resolve(&LanguageTag::parse(locale).unwrap())
                .expect("resolve locale");
            assert_eq!(
                resolved.render(&Message::new(id)).expect("render copy"),
                *copy,
                "{} in {locale}",
                cells[0]
            );
        }
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn missing_catalog_tex_outline_ids_show_unavailable_placeholders() {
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
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    let mut count = 0;
    for id in MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.key().starts_with("tex.outline"))
    {
        assert!(!id.critical() && id.argument_names().is_empty(), "{id:?}");
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
        count += 1;
    }
    assert_eq!(count, 3);
}
