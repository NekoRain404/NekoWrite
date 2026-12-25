use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageId, RawMessage, RenderError,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"note.save_copy.action|Save a copy to a new file…|将副本另存到新文件…|將副本另存到新檔案…|コピーを新しいファイルに保存…|새 파일에 사본 저장…|Guardar una copia en un archivo nuevo…
note.save_copy.pending|Waiting for a new file path…|等待选择新文件路径…|等待選取新檔案路徑…|新しいファイルのパスを待っています…|새 파일 경로를 기다리는 중…|Esperando la ruta de un archivo nuevo…
note.save_copy.running|Saving a copy…|正在保存副本…|正在儲存副本…|コピーを保存しています…|사본 저장 중…|Guardando una copia…
note.save_copy.saved|A copy was saved to the selected new file. This document and its save state were not changed.|已将副本保存到所选新文件。此文档及其保存状态未更改。|已將副本儲存到所選新檔案。此文件及其儲存狀態未變更。|コピーを選択した新しいファイルに保存しました。この文書と保存状態は変更されていません。|선택한 새 파일에 사본을 저장했습니다. 이 문서와 저장 상태는 변경되지 않았습니다.|Se guardó una copia en el archivo nuevo seleccionado. Este documento y su estado de guardado no cambiaron.
note.save_copy.saved_prompt_single|A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to close or Cancel to keep it.|已将副本保存到所选新文件。此标签页仍有未保存的更改；请选择“放弃更改”以关闭，或选择“取消”以保留。|已將副本儲存到所選新檔案。此分頁仍有未儲存的變更；請選擇「捨棄變更」以關閉，或選擇「取消」以保留。|コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。|선택한 새 파일에 사본을 저장했습니다. 이 탭에는 아직 저장되지 않은 변경 사항이 있습니다. 닫으려면 변경 사항 버리기를, 탭을 유지하려면 취소를 선택하세요.|Se guardó una copia en el archivo nuevo seleccionado. Esta pestaña aún tiene cambios sin guardar; elige Descartar para cerrar o Cancelar para conservarla.
note.save_copy.saved_prompt_window|A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to continue closing or Cancel to keep it.|已将副本保存到所选新文件。此标签页仍有未保存的更改；请选择“放弃更改”以继续关闭，或选择“取消”以保留。|已將副本儲存到所選新檔案。此分頁仍有未儲存的變更；請選擇「捨棄變更」以繼續關閉，或選擇「取消」以保留。|コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じる操作を続けるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。|선택한 새 파일에 사본을 저장했습니다. 이 탭에는 아직 저장되지 않은 변경 사항이 있습니다. 닫기 작업을 계속하려면 변경 사항 버리기를, 탭을 유지하려면 취소를 선택하세요.|Se guardó una copia en el archivo nuevo seleccionado. Esta pestaña aún tiene cambios sin guardar; elige Descartar para continuar cerrando o Cancelar para conservarla.
note.save_copy.cancelled|Save copy cancelled; no file was written.|已取消保存副本；未写入文件。|已取消儲存副本；未寫入檔案。|コピーの保存をキャンセルしました。ファイルは書き込まれていません。|사본 저장이 취소되었습니다. 파일이 작성되지 않았습니다.|Se canceló el guardado de la copia; no se escribió ningún archivo.
note.save_copy.dialog_unavailable|The save dialog is unavailable; no file was written.|保存对话框不可用；未写入文件。|儲存對話方塊無法使用；未寫入檔案。|保存ダイアログを使用できません。ファイルは書き込まれていません。|저장 대화상자를 사용할 수 없습니다. 파일이 작성되지 않았습니다.|El diálogo de guardado no está disponible; no se escribió ningún archivo.
note.save_copy.path_invalid|The selected path cannot be used as a new file; no file was written.|所选路径不能用作新文件；未写入文件。|所選路徑無法作為新檔案使用；未寫入檔案。|選択したパスは新しいファイルとして使用できません。ファイルは書き込まれていません。|선택한 경로를 새 파일로 사용할 수 없습니다. 파일이 작성되지 않았습니다.|La ruta seleccionada no se puede usar como archivo nuevo; no se escribió ningún archivo.
note.save_copy.extension|The selected file name must end in .md or .mdx; no file was written.|所选文件名必须以 .md 或 .mdx 结尾；未写入文件。|所選檔名必須以 .md 或 .mdx 結尾；未寫入檔案。|選択したファイル名は .md または .mdx で終わる必要があります。ファイルは書き込まれていません。|선택한 파일 이름은 .md 또는 .mdx로 끝나야 합니다. 파일이 작성되지 않았습니다.|El nombre del archivo seleccionado debe terminar en .md o .mdx; no se escribió ningún archivo.
note.save_copy.too_large|The note is larger than the 8 MiB copy limit; no file was written.|笔记超过 8 MiB 的副本上限；未写入文件。|筆記超過 8 MiB 的副本上限；未寫入檔案。|ノートが 8 MiB のコピー上限を超えています。ファイルは書き込まれていません。|노트가 8 MiB 사본 한도를 초과합니다. 파일이 작성되지 않았습니다.|La nota supera el límite de copia de 8 MiB; no se escribió ningún archivo.
note.save_copy.exists|The selected file already exists; nothing was overwritten.|所选文件已存在；未覆盖任何内容。|所選檔案已存在；未覆寫任何內容。|選択したファイルはすでに存在します。何も上書きされていません。|선택한 파일이 이미 있습니다. 아무것도 덮어쓰지 않았습니다.|El archivo seleccionado ya existe; no se sobrescribió nada.
note.save_copy.conflict|The selected path could not be safely used as a new file; nothing was overwritten or written.|所选路径无法安全地用作新文件；未覆盖或写入任何内容。|所選路徑無法安全地作為新檔案使用；未覆寫或寫入任何內容。|選択したパスを新しいファイルとして安全に使用できません。何も上書きまたは書き込みされていません。|선택한 경로를 새 파일로 안전하게 사용할 수 없습니다. 아무것도 덮어쓰거나 작성하지 않았습니다.|La ruta seleccionada no se pudo usar de forma segura como archivo nuevo; no se sobrescribió ni escribió nada.
note.save_copy.parent_missing|The selected file's folder no longer exists; no file was written.|所选文件所在的文件夹已不存在；未写入文件。|所選檔案所在的資料夾已不存在；未寫入檔案。|選択したファイルのフォルダーはもう存在しません。ファイルは書き込まれていません。|선택한 파일의 폴더가 더 이상 존재하지 않습니다. 파일이 작성되지 않았습니다.|La carpeta del archivo seleccionado ya no existe; no se escribió ningún archivo.
note.save_copy.parent_not_directory|The selected file's parent is not a directory; no file was written.|所选文件的父级不是目录；未写入文件。|所選檔案的父層不是目錄；未寫入檔案。|選択したファイルの親がディレクトリではありません。ファイルは書き込まれていません。|선택한 파일의 상위 항목이 디렉터리가 아닙니다. 파일이 작성되지 않았습니다.|El elemento padre del archivo seleccionado no es un directorio; no se escribió ningún archivo.
note.save_copy.symlink|The selected path is a symlink or contains a symlink; it was not followed and no file was written.|所选路径是符号链接或包含符号链接；未跟随该链接，也未写入文件。|所選路徑是符號連結或包含符號連結；未跟隨該連結，也未寫入檔案。|選択したパスはシンボリック リンク、またはシンボリック リンクを含んでいます。たどらず、ファイルも書き込まれていません。|선택한 경로는 심볼릭 링크이거나 심볼릭 링크를 포함합니다. 따르지 않았고 파일도 작성되지 않았습니다.|La ruta seleccionada es un enlace simbólico o contiene uno; no se siguió y no se escribió ningún archivo.
note.save_copy.permission|The selected folder could not be written: permission denied; no file was written.|无法写入所选文件夹：权限被拒绝；未写入文件。|無法寫入所選資料夾：權限遭拒；未寫入檔案。|選択したフォルダーに書き込めませんでした（アクセス許可が拒否されました）。ファイルは書き込まれていません。|선택한 폴더에 쓸 수 없었습니다(권한 거부). 파일이 작성되지 않았습니다.|No se pudo escribir en la carpeta seleccionada: permiso denegado; no se escribió ningún archivo.
note.save_copy.unsupported|The required safe create-only open is not supported here; no fallback was attempted and no file was written.|此环境不支持所需的安全仅创建打开方式；未尝试回退，也未写入文件。|此環境不支援所需的安全僅建立開啟方式；未嘗試退回方案，也未寫入檔案。|必要な安全な作成専用オープンはここではサポートされていません。フォールバックは試さず、ファイルも書き込まれていません。|필요한 안전한 생성 전용 열기가 여기에서 지원되지 않습니다. 대체 방법을 시도하지 않았고 파일도 작성되지 않았습니다.|La apertura segura de solo creación requerida no es compatible aquí; no se intentó ninguna alternativa y no se escribió ningún archivo.
note.save_copy.os_error|The copy could not be written because of an operating-system error; no file was created.|由于操作系统错误，无法写入副本；未创建文件。|由於作業系統錯誤，無法寫入副本；未建立檔案。|オペレーティング システムのエラーのため、コピーを書き込めませんでした。ファイルは作成されていません。|운영 체제 오류로 인해 사본을 쓸 수 없었습니다. 파일이 생성되지 않았습니다.|No se pudo escribir la copia por un error del sistema operativo; no se creó ningún archivo.
note.save_copy.cancelled_prepublish|Saving the copy was cancelled before the file was published; no new file was created.|在文件发布前已取消保存副本；未创建新文件。|在檔案發布前已取消儲存副本；未建立新檔案。|ファイルが公開される前にコピーの保存がキャンセルされました。新しいファイルは作成されていません。|파일이 게시되기 전에 사본 저장이 취소되었습니다. 새 파일이 생성되지 않았습니다.|Se canceló el guardado de la copia antes de publicar el archivo; no se creó ningún archivo nuevo.
note.save_copy.not_published|The copy could not be written; no new file was created.|无法写入副本；未创建新文件。|無法寫入副本；未建立新檔案。|コピーを書き込めませんでした。新しいファイルは作成されていません。|사본을 쓸 수 없었습니다. 새 파일이 생성되지 않았습니다.|No se pudo escribir la copia; no se creó ningún archivo nuevo.
note.save_copy.unconfirmed|The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying.|无法确认副本；所选文件可能已存在，也可能不存在。重试前请检查该路径。|無法確認副本；所選檔案可能已存在，也可能不存在。重試前請檢查該路徑。|コピーを確認できませんでした。選択したファイルが存在する場合も存在しない場合もあります。再試行する前にパスを確認してください。|사본을 확인할 수 없었습니다. 선택한 파일이 존재하거나 존재하지 않을 수 있습니다. 다시 시도하기 전에 경로를 확인하세요.|No se pudo confirmar la copia; el archivo seleccionado puede existir o no. Comprueba la ruta antes de reintentar.
note.save_copy.state_changed|The copy was not started because the window state changed; no file was written.|由于窗口状态已更改，副本保存未启动；未写入文件。|由於視窗狀態已改變，副本儲存未啟動；未寫入檔案。|ウィンドウの状態が変わったため、コピーは開始されませんでした。ファイルは書き込まれていません。|창 상태가 바뀌어 사본이 시작되지 않았습니다. 파일이 작성되지 않았습니다.|La copia no se inició porque cambió el estado de la ventana; no se escribió ningún archivo.
note.save_copy.busy|Another copy operation is still finishing; no file was written.|另一个副本操作仍在完成中；未写入文件。|另一個副本操作仍在完成中；未寫入檔案。|別のコピー操作がまだ完了していません。ファイルは書き込まれていません。|다른 사본 작업이 아직 끝나지 않았습니다. 파일이 작성되지 않았습니다.|Otra operación de copia aún se está terminando; no se escribió ningún archivo.
note.save_copy.ticket_exhausted|Could not start saving a copy because the in-memory ticket is exhausted; no file was written.|无法开始保存副本，因为内存票据已耗尽；未写入文件。|無法開始儲存副本，因為記憶體票券已耗盡；未寫入檔案。|メモリ内のチケットを使い切ったため、コピーの保存を開始できませんでした。ファイルは書き込まれていません。|메모리 티켓을 모두 사용하여 사본 저장을 시작할 수 없었습니다. 파일이 작성되지 않았습니다.|No se pudo iniciar el guardado de una copia porque el ticket en memoria está agotado; no se escribió ningún archivo.
note.save_copy.worker_panic|The copy worker stopped unexpectedly. The selected file may or may not exist; check the path.|副本工作线程意外停止。所选文件可能已存在，也可能不存在；请检查该路径。|副本工作執行緒意外停止。所選檔案可能已存在，也可能不存在；請檢查該路徑。|コピー ワーカーが予期せず停止しました。選択したファイルが存在する場合も存在しない場合もあります。パスを確認してください。|사본 작업자가 예기치 않게 중지되었습니다. 선택한 파일이 존재하거나 존재하지 않을 수 있습니다. 경로를 확인하세요.|El proceso de copia se detuvo inesperadamente. El archivo seleccionado puede existir o no; comprueba la ruta.
note.undo|Undo|撤销|復原|元に戻す|실행 취소|Deshacer
note.redo|Redo|重做|重做|やり直す|다시 실행|Rehacer
note.history.revision_exhausted|Could not change the text because the revision sequence is exhausted; the history was not changed.|无法更改文本，因为修订序列已耗尽；历史记录未更改。|無法變更文字，因為修訂序列已耗盡；歷史記錄未變更。|リビジョン順序を使い切ったためテキストを変更できませんでした。履歴は変更されていません。|리비전 순번을 모두 사용하여 텍스트를 변경할 수 없었습니다. 기록은 변경되지 않았습니다.|No se pudo cambiar el texto porque la secuencia de revisiones está agotada; el historial no cambió.
note.rename.action|Rename…|重命名…|重新命名…|名前を変更…|이름 바꾸기…|Renombrar…
note.rename.input_label|Document title|文档标题|文件標題|文書タイトル|문서 제목|Título del documento
note.rename.confirm|Save title|保存标题|儲存標題|タイトルを保存|제목 저장|Guardar título
note.rename.empty|Enter a title; the title was not changed.|请输入标题；标题未更改。|請輸入標題；標題未變更。|タイトルを入力してください。タイトルは変更されていません。|제목을 입력하세요. 제목은 변경되지 않았습니다.|Introduce un título; el título no cambió.
note.rename.too_long|The title is too long; the title was not changed.|标题过长；标题未更改。|標題過長；標題未變更。|タイトルが長すぎます。タイトルは変更されていません。|제목이 너무 깁니다. 제목은 변경되지 않았습니다.|El título es demasiado largo; el título no cambió.
note.rename.tab_missing|The tab is no longer open; the title was not changed.|该标签页已不再打开；标题未更改。|該分頁已不再開啟；標題未變更。|タブはもう開かれていません。タイトルは変更されていません。|탭이 더 이상 열려 있지 않습니다. 제목은 변경되지 않았습니다.|La pestaña ya no está abierta; el título no cambió."#;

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

#[test]
fn note_actions_copy_is_exact_in_six_locales() {
    let mut count = 0;
    let mut keys = std::collections::BTreeSet::new();
    for row in TABLE.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
        assert!(keys.insert(cells[0]), "duplicate key {}", cells[0]);
        assert!(!id.critical(), "{:?} must be non-critical", id);
        assert!(id.argument_names().is_empty(), "{:?} args", id);
        assert!(!id.plural(), "{:?} plural", id);
        let message = Message::new(id);
        for (locale, copy) in LOCALES.iter().zip(&cells[1..]) {
            assert_eq!(
                resolved(locale).render(&message).expect("render copy"),
                *copy,
                "{} in {locale}",
                cells[0]
            );
        }
        count += 1;
    }
    assert_eq!(count, 35);
    assert_eq!(keys.len(), 35);
}

#[test]
fn wrong_arguments_and_wrong_id_arguments_are_rejected() {
    let en = resolved("en");
    for row in TABLE.lines() {
        let key = row.split('|').next().unwrap();
        let id = id_for_key(key);
        assert!(matches!(
            en.render(&Message::with_text(id, "x", "1")),
            Err(RenderError::Arguments(found)) if found == id
        ));
    }
    assert!(matches!(
        en.render(&Message::with_text(MessageId::NoteUntitledMd, "x", "1")),
        Err(RenderError::Arguments(MessageId::NoteUntitledMd))
    ));
    assert!(matches!(
        en.render(&Message::count(MessageId::NoteUndo, 1)),
        Err(RenderError::Arguments(MessageId::NoteUndo))
    ));
}

fn critical_only_entries() -> Vec<RawMessage> {
    MessageId::ALL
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
        .collect()
}

#[test]
fn missing_noncritical_ids_render_unavailable_without_error() {
    let locale = LanguageTag::parse("en").unwrap();
    let set = CatalogSet::from_catalogs(vec![
        Catalog::new(locale.clone(), 1, &critical_only_entries()).unwrap(),
    ])
    .unwrap();
    let resolved = set.resolve(&locale).unwrap();
    for row in TABLE.lines() {
        let key = row.split('|').next().unwrap();
        let id = id_for_key(key);
        assert!(resolved.diagnostics().iter().any(|d| matches!(
            d,
            Diagnostic::MissingMessage { id: missing, .. } if *missing == id
        )));
        assert_eq!(
            resolved.render(&Message::new(id)).unwrap(),
            "[unavailable]",
            "{key}"
        );
    }
}

#[test]
fn missing_language_falls_back_to_english() {
    let locale = LanguageTag::parse("ja").unwrap();
    let english = LanguageTag::parse("en").unwrap();
    let mut entries = critical_only_entries();
    entries.push(RawMessage::plain(MessageId::NoteCopyBusy, "x"));
    let en = Catalog::new(english.clone(), 1, &entries).unwrap();
    let ja_entries: Vec<RawMessage> = entries
        .iter()
        .copied()
        .filter(|entry| entry.id != MessageId::NoteCopyBusy)
        .collect();
    let ja = Catalog::new(locale.clone(), 1, &ja_entries).unwrap();
    let set = CatalogSet::from_catalogs(vec![en, ja]).unwrap();
    let resolved = set.resolve(&locale).unwrap();
    assert_eq!(
        resolved
            .render(&Message::new(MessageId::NoteCopyBusy))
            .unwrap(),
        "x"
    );
    assert!(resolved.diagnostics().iter().any(|d| matches!(
        d,
        Diagnostic::MissingMessage {
            id: MessageId::NoteCopyBusy,
            ..
        }
    )));
}

#[test]
fn missing_critical_close_title_still_returns_missing_critical() {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = critical_only_entries()
        .into_iter()
        .filter(|entry| entry.id != MessageId::NoteCloseTabTitle)
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale.clone(), 1, &entries).unwrap()])
        .unwrap();
    let resolved = set.resolve(&locale).unwrap();
    let message = Message::with_texts(
        MessageId::NoteCloseTabTitle,
        &[("display", "1"), ("title", "Untitled MD")],
    );
    assert_eq!(
        resolved.render(&message),
        Err(RenderError::MissingCritical(MessageId::NoteCloseTabTitle))
    );
    assert!(MessageId::Close.critical());
}

#[test]
fn rename_cancel_reuses_existing_note_close_cancel() {
    assert_eq!(MessageId::NoteCloseCancel.key(), "note.close.cancel");
    assert!(!MessageId::NoteCloseCancel.critical());
    assert!(MessageId::NoteCloseCancel.argument_names().is_empty());
    for (locale, copy) in
        LOCALES
            .iter()
            .zip(["Cancel", "取消", "取消", "キャンセル", "취소", "Cancelar"])
    {
        assert_eq!(
            resolved(locale)
                .render(&Message::new(MessageId::NoteCloseCancel))
                .unwrap(),
            copy,
            "{locale}"
        );
    }
}
