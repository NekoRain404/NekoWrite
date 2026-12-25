use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

#[test]
fn tex_copy_is_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let table = "\
tex.copy.action|Save a copy…|另存为副本…|另存為副本…|コピーを保存…|사본 저장…|Guardar una copia…\n\
tex.copy.pending|Waiting for a new file path…|等待选择新文件路径…|等待選取新檔案路徑…|新しいファイルのパスを選択してください…|새 파일 경로를 선택하세요…|Esperando una ruta para el nuevo archivo…\n\
tex.copy.running|Saving a copy…|正在保存副本…|正在儲存副本…|コピーを保存しています…|사본을 저장하는 중…|Guardando una copia…\n\
tex.copy.saved|A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.|已将此操作开始时源内容的副本保存到所选新文件。此标签页及其保存状态未更改。|已將此操作開始時來源內容的副本儲存到所選新檔案。此分頁及其儲存狀態未變更。|この操作を開始した時点のソースのコピーを、選択した新しいファイルに保存しました。このタブと保存状態は変更されていません。|이 작업을 시작했을 때의 소스 사본을 선택한 새 파일에 저장했습니다. 이 탭과 저장 상태는 변경되지 않았습니다.|Se guardó una copia del origen tal como estaba al iniciar esta acción en el nuevo archivo seleccionado. Esta pestaña y su estado de guardado no cambiaron.\n\
tex.copy.cancelled|Save copy cancelled; no file was written.|已取消保存副本；未写入文件。|已取消儲存副本；未寫入檔案。|コピーの保存をキャンセルしました。ファイルは書き込まれていません。|사본 저장을 취소했으며 파일을 쓰지 않았습니다.|Se canceló el guardado de la copia; no se escribió ningún archivo.\n\
tex.copy.not_created|The copy could not be written; no new file was created.|无法写入副本；未创建新文件。|無法寫入副本；未建立新檔案。|コピーを書き込めませんでした。新しいファイルは作成されていません。|사본을 쓸 수 없었으며 새 파일이 생성되지 않았습니다.|No se pudo escribir la copia; no se creó ningún archivo nuevo.\n\
tex.copy.unknown|The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying. This tab was not changed.|无法确认副本结果；所选文件可能已存在，也可能不存在。重试前请检查该路径。此标签页未更改。|無法確認副本結果；所選檔案可能已存在，也可能不存在。重試前請檢查該路徑。此分頁未變更。|コピーの結果を確認できません。選択したファイルが存在するかどうかは不明です。再試行する前にパスを確認してください。このタブは変更されていません。|사본 결과를 확인할 수 없습니다. 선택한 파일이 존재할 수도 있고 없을 수도 있습니다. 다시 시도하기 전에 경로를 확인하세요. 이 탭은 변경되지 않았습니다.|No se pudo confirmar la copia; es posible que el archivo seleccionado exista o no. Comprueba la ruta antes de reintentar. Esta pestaña no cambió.\n\
tex.copy.not_started|The copy could not be started; no file was written.|无法开始保存副本；未写入文件。|無法開始儲存副本；未寫入檔案。|コピーを開始できませんでした。ファイルは書き込まれていません。|사본 저장을 시작할 수 없었으며 파일을 쓰지 않았습니다.|No se pudo iniciar la copia; no se escribió ningún archivo.";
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
    assert_eq!(count, 8);
}

#[test]
fn missing_catalog_tex_copy_ids_show_unavailable_placeholders() {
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
        .filter(|id| id.key().starts_with("tex.copy"))
    {
        assert!(!id.critical() && id.argument_names().is_empty(), "{id:?}");
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
        count += 1;
    }
    assert_eq!(count, 8);
}
