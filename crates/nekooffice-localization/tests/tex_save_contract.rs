use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

#[test]
fn tex_save_copy_is_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let table = "\
tex.save|Save…|保存…|儲存…|保存…|저장…|Guardar…\n\
tex.save.pending|Waiting for a save location…|等待选择保存位置…|等待選取儲存位置…|保存先を選択してください…|저장 위치를 선택하세요…|Esperando una ubicación para guardar…\n\
tex.save.running|Saving…|正在保存…|正在儲存…|保存しています…|저장 중…|Guardando…\n\
tex.save.saved|Saved to the selected file.|已保存到所选文件。|已儲存到所選檔案。|選択したファイルに保存しました。|선택한 파일에 저장했습니다.|Guardado en el archivo seleccionado.\n\
tex.save.still_dirty|Saved the captured version; newer edits are still unsaved.|已保存捕获的版本；之后的新编辑仍未保存。|已儲存擷取的版本；之後的新編輯仍未儲存。|取得した時点の内容を保存しました。その後の編集はまだ保存されていません。|캡처한 버전을 저장했지만 이후 편집 내용은 아직 저장되지 않았습니다.|Se guardó la versión capturada; las ediciones posteriores siguen sin guardarse.\n\
tex.save.cancelled|Save cancelled; no file was written.|已取消保存；未写入文件。|已取消儲存；未寫入檔案。|保存をキャンセルしました。ファイルは書き込まれていません。|저장을 취소했으며 파일을 쓰지 않았습니다.|Se canceló el guardado; no se escribió ningún archivo.\n\
tex.save.exists|The selected file already exists; nothing was overwritten.|所选文件已存在；未覆盖任何内容。|所選檔案已存在；未覆寫任何內容。|選択したファイルは既に存在するため、何も上書きされませんでした。|선택한 파일이 이미 있어 아무것도 덮어쓰지 않았습니다.|El archivo seleccionado ya existe; no se sobrescribió nada.\n\
tex.save.not_created|The file could not be saved; no file was written.|无法保存文件；未写入任何文件。|無法儲存檔案；未寫入任何檔案。|ファイルを保存できず、何も書き込まれませんでした。|파일을 저장할 수 없어 아무 파일도 쓰지 않았습니다.|No se pudo guardar el archivo; no se escribió ningún archivo.\n\
tex.save.not_tex|The selected file name must end in .tex; no file was written.|所选文件名必须以 .tex 结尾；未写入文件。|所選檔案名稱必須以 .tex 結尾；未寫入檔案。|選択したファイル名は .tex で終わる必要があります。ファイルは書き込まれていません。|선택한 파일 이름은 .tex로 끝나야 하며 파일을 쓰지 않았습니다.|El nombre del archivo seleccionado debe terminar en .tex; no se escribió ningún archivo.\n\
tex.save.unknown|The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.|无法确认保存结果；所选文件可能已创建，也可能没有。由于结果未知，保存和关闭已被阻止。|無法確認儲存結果；所選檔案可能已建立，也可能沒有。由於結果未知，儲存與關閉已被阻止。|保存結果を確認できません。選択したファイルが作成されたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 결과를 확인할 수 없습니다. 선택한 파일이 생성되었을 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|No se pudo confirmar el guardado; es posible que el archivo se haya creado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.\n\
tex.save.bound|No unsaved changes.|没有未保存的更改。|沒有未儲存的變更。|未保存の変更はありません。|저장되지 않은 변경 사항이 없습니다.|No hay cambios sin guardar.\n\
tex.save.blocked|Save is unavailable while another operation is in progress.|另一项操作正在进行时无法保存。|另一項作業正在進行時無法儲存。|別の操作が進行中のため保存できません。|다른 작업이 진행 중이라 저장할 수 없습니다.|No se puede guardar mientras otra operación está en curso.\n\
tex.save.not_started|The save could not be started; no file was written.|无法开始保存；未写入文件。|無法開始儲存；未寫入檔案。|保存を開始できなかったため、ファイルは書き込まれていません。|저장을 시작할 수 없어 파일을 쓰지 않았습니다.|No se pudo iniciar el guardado; no se escribió ningún archivo.\n\
tex.save.stale|The save result could not be applied because the tab changed; the file may or may not have been created. Check it before retrying.|标签页已变化，无法应用保存结果；所选文件可能已创建，也可能没有。重试前请检查。|分頁已變更，無法套用儲存結果；所選檔案可能已建立，也可能沒有。重試前請檢查。|タブが変わったため保存結果を反映できませんでした。ファイルが作成されたかどうかは不明です。再試行する前に確認してください。|탭이 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 생성되었을 수도 있습니다. 다시 시도하기 전에 확인하세요.|No se pudo aplicar el resultado del guardado porque la pestaña cambió; es posible que el archivo se haya creado o no. Compruébalo antes de reintentar.\n\
tex.save.bound_action|Save|保存|儲存|保存|저장|Guardar\n\
tex.save.replaced|Saved to the file.|已保存到文件。|已儲存到檔案。|ファイルに保存しました。|파일에 저장했습니다.|Guardado en el archivo.\n\
tex.save.replace_cancelled|Save cancelled; nothing was overwritten.|已取消保存；未覆盖任何内容。|已取消儲存；未覆寫任何內容。|保存をキャンセルしました。何も上書きされていません。|저장을 취소했으며 아무것도 덮어쓰지 않았습니다.|Se canceló el guardado; no se sobrescribió nada.\n\
tex.save.replace_unknown|The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.|无法确认保存结果；文件可能已被替换，也可能没有。由于结果未知，保存和关闭已被阻止。|無法確認儲存結果；檔案可能已被替換，也可能沒有。由於結果未知，儲存與關閉已被阻止。|保存結果を確認できません。ファイルが置き換えられたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 결과를 확인할 수 없습니다. 파일이 바뀌었을 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|No se pudo confirmar el guardado; es posible que el archivo se haya reemplazado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.\n\
tex.save.replace_not_started|The save could not be started; nothing was overwritten.|无法开始保存；未覆盖任何内容。|無法開始儲存；未覆寫任何內容。|保存を開始できませんでした。何も上書きされていません。|저장을 시작할 수 없었으며 아무것도 덮어쓰지 않았습니다.|No se pudo iniciar el guardado; no se sobrescribió nada.\n\
tex.save.replace_stale|The save result could not be applied because the tab changed; the file may or may not have been replaced. Check it before retrying.|标签页已变化，无法应用保存结果；文件可能已被替换，也可能没有。重试前请检查。|分頁已變更，無法套用儲存結果；檔案可能已被替換，也可能沒有。重試前請檢查。|タブが変わったため保存結果を反映できませんでした。ファイルが置き換えられたかどうかは不明です。再試行する前に確認してください。|탭이 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 바뀌었을 수도 있습니다. 다시 시도하기 전에 확인하세요.|No se pudo aplicar el resultado del guardado porque la pestaña cambió; es posible que el archivo se haya reemplazado o no. Compruébalo antes de reintentar.\n\
tex.save.replaced_stale|The file was replaced, but the tab changed before the save could be applied; this tab was not marked saved.|文件已被替换，但在应用保存结果前标签页已变化；此标签页未标记为已保存。|檔案已被替換，但在套用儲存結果前分頁已變更；此分頁未標記為已儲存。|ファイルは置き換えられましたが、保存結果を反映する前にタブが変わりました。このタブは保存済みとして記録されていません。|파일은 바뀌었지만 저장 결과를 적용하기 전에 탭이 변경되었습니다. 이 탭은 저장됨으로 표시되지 않았습니다.|El archivo se reemplazó, pero la pestaña cambió antes de aplicar el guardado; esta pestaña no se marcó como guardada.\n\
tex.save.no_baseline|This file cannot be saved because its verified baseline is unavailable; nothing was overwritten.|此文件无法保存，因为无法获得经过验证的基线；未覆盖任何内容。|此檔案無法儲存，因為無法取得經過驗證的基準；未覆寫任何內容。|検証済みのベースラインが利用できないため、このファイルは保存できません。何も上書きされていません。|검증된 기준선을 사용할 수 없어 이 파일을 저장할 수 없습니다. 아무것도 덮어쓰지 않았습니다.|No se puede guardar este archivo porque su línea base verificada no está disponible; no se sobrescribió nada.\n\
tex.save.changed|The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.|文件自上次保存后已在磁盘上发生变化；未覆盖任何内容。你的编辑仍未保存。|檔案自上次儲存後已在磁碟上變更；未覆寫任何內容。你的編輯仍未儲存。|前回保存してからファイルがディスク上で変更されています。何も上書きされていません。編集内容はまだ保存されていません。|마지막 저장 이후 디스크의 파일이 변경되었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.|El archivo cambió en disco desde la última vez que se guardó; no se sobrescribió nada. Tus cambios siguen sin guardar.\n\
tex.save.missing|The saved file or its folder no longer exists; nothing was overwritten. Your edits are still unsaved.|已保存的文件或其文件夹已不存在；未覆盖任何内容。你的编辑仍未保存。|已儲存的檔案或其資料夾已不存在；未覆寫任何內容。你的編輯仍未儲存。|保存されたファイルまたはそのフォルダーが存在しません。何も上書きされていません。編集内容はまだ保存されていません。|저장된 파일 또는 해당 폴더가 더 이상 존재하지 않습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.|El archivo guardado o su carpeta ya no existe; no se sobrescribió nada. Tus cambios siguen sin guardar.\n\
tex.save.unsafe|The saved file or its folder is not safe for replacement; nothing was overwritten. Your edits are still unsaved.|已保存的文件或其文件夹不适合安全替换；未覆盖任何内容。你的编辑仍未保存。|已儲存的檔案或其資料夾不適合安全替換；未覆寫任何內容。你的編輯仍未儲存。|保存されたファイルまたはそのフォルダーは安全に置き換えられません。何も上書きされていません。編集内容はまだ保存されていません。|저장된 파일 또는 해당 폴더를 안전하게 바꿀 수 없습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.|El archivo guardado o su carpeta no es seguro para reemplazarlo; no se sobrescribió nada. Tus cambios siguen sin guardar.\n\
tex.save.permission|The file could not be overwritten: permission denied; nothing was overwritten. Your edits are still unsaved.|无法覆盖文件：权限被拒绝；未覆盖任何内容。你的编辑仍未保存。|無法覆寫檔案：權限遭拒；未覆寫任何內容。你的編輯仍未儲存。|ファイルを上書きできませんでした。アクセス許可が拒否されました。何も上書きされていません。編集内容はまだ保存されていません。|파일을 덮어쓸 수 없습니다. 권한이 거부되었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.|No se pudo sobrescribir el archivo: permiso denegado; no se sobrescribió nada. Tus cambios siguen sin guardar.\n\
tex.save.replace_failed|The file could not be overwritten because of an operating-system error; nothing was overwritten. Your edits are still unsaved.|由于操作系统错误，无法覆盖文件；未覆盖任何内容。你的编辑仍未保存。|由於作業系統錯誤，無法覆寫檔案；未覆寫任何內容。你的編輯仍未儲存。|オペレーティングシステムのエラーによりファイルを上書きできませんでした。何も上書きされていません。編集内容はまだ保存されていません。|운영 체제 오류로 파일을 덮어쓸 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.|No se pudo sobrescribir el archivo debido a un error del sistema operativo; no se sobrescribió nada. Tus cambios siguen sin guardar.\n\
tex.save.too_large|The document is larger than the 8 MiB save limit; nothing was overwritten.|文档超过 8 MiB 的保存上限；未覆盖任何内容。|文件超過 8 MiB 的儲存上限；未覆寫任何內容。|文書が 8 MiB の保存上限を超えています。何も上書きされていません。|문서가 8 MiB 저장 한도를 초과했습니다. 아무것도 덮어쓰지 않았습니다.|El documento supera el límite de guardado de 8 MiB; no se sobrescribió nada.";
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
    assert_eq!(count, 28);
}

#[test]
fn missing_catalog_tex_save_ids_show_unavailable_placeholders() {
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
        .filter(|id| id.key().starts_with("tex.save"))
    {
        assert!(!id.critical() && id.argument_names().is_empty(), "{id:?}");
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
        count += 1;
    }
    assert_eq!(count, 28);
}
