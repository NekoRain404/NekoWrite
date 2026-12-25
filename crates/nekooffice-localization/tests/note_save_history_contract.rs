use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogError, CatalogSet, Diagnostic, LanguageTag, Message, MessageArg, MessageId,
    RawMessage, RenderError,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"note.save_history.action|Save history…|保存历史记录…|儲存歷史記錄…|保存履歴…|저장 기록…|Historial de guardado…
note.save_history.title|Save history|保存历史记录|儲存歷史記錄|保存履歴|저장 기록|Historial de guardado
note.save_history.description|Versions saved before this file was overwritten. Restoring creates a new copy; it does not change the current file or this tab.|此文件被覆盖前保存的版本。恢复会创建新副本，不会更改当前文件或此标签页。|此檔案被覆寫前儲存的版本。還原會建立新副本，不會變更目前檔案或此分頁。|このファイルが上書きされる前に保存されたバージョンです。復元すると新しいコピーが作成され、現在のファイルやこのタブは変更されません。|이 파일을 덮어쓰기 전에 저장된 버전입니다. 복원하면 새 사본이 만들어지며 현재 파일이나 이 탭은 변경되지 않습니다.|Versiones guardadas antes de que se sobrescribiera este archivo. Restaurar crea una copia nueva; no cambia el archivo actual ni esta pestaña.
note.save_history.empty|No saved versions for this file yet.|此文件尚无已保存的版本。|此檔案尚無已儲存的版本。|このファイルにはまだ保存されたバージョンがありません。|이 파일에 저장된 버전이 아직 없습니다.|Todavía no hay versiones guardadas para este archivo.
note.save_history.loading|Loading save history…|正在加载保存历史记录…|正在載入儲存歷史記錄…|保存履歴を読み込んでいます…|저장 기록을 불러오는 중…|Cargando el historial de guardado…
note.save_history.unavailable|Save history is unavailable for the current data folder. No file was changed.|当前数据文件夹无法使用保存历史记录。未更改任何文件。|目前資料資料夾無法使用儲存歷史記錄。未變更任何檔案。|現在のデータフォルダーでは保存履歴を利用できません。ファイルは変更されていません。|현재 데이터 폴더에서는 저장 기록을 사용할 수 없습니다. 파일은 변경되지 않았습니다.|El historial de guardado no está disponible para la carpeta de datos actual. No se cambió ningún archivo.
note.save_history.load_failed|Save history could not be loaded. Try again.|无法加载保存历史记录。请重试。|無法載入儲存歷史記錄。請重試。|保存履歴を読み込めませんでした。もう一度お試しください。|저장 기록을 불러올 수 없습니다. 다시 시도하세요.|No se pudo cargar el historial de guardado. Inténtalo de nuevo.
note.save_history.earlier_path|Earlier path history — confirm before restoring|较早路径的历史记录 — 恢复前请确认|較早路徑的歷史記錄 — 還原前請確認|以前のパスの履歴 — 復元前に確認してください|이전 경로 기록 — 복원하기 전에 확인하세요|Historial de una ruta anterior — confirma antes de restaurar
note.save_history.confirm|These versions may belong to another file at this path. Restore as copy anyway…|这些版本可能属于此路径上的另一个文件。仍要作为副本恢复…|這些版本可能屬於此路徑上的另一個檔案。仍要作為副本還原…|これらのバージョンはこのパスの別のファイルに属している可能性があります。それでもコピーとして復元…|이 버전들은 이 경로의 다른 파일에 속할 수 있습니다. 그래도 사본으로 복원…|Estas versiones pueden pertenecer a otro archivo en esta ruta. Restaurar como copia de todos modos…
note.save_history.unreconciled|Unreconciled — kept for safety|未对账 — 为安全保留|未對帳 — 為安全保留|未照合 — 安全のため保持|미조정 — 안전을 위해 보존|Sin reconciliar — conservado por seguridad
note.save_history.protected|Protected|已保护|已保護|保護済み|보호됨|Protegido
note.save_history.restore|Restore as copy…|作为副本恢复…|作為副本還原…|コピーとして復元…|사본으로 복원…|Restaurar como copia…
note.save_history.restore_confirm|Restore as copy anyway…|仍作为副本恢复…|仍作為副本還原…|それでもコピーとして復元…|그래도 사본으로 복원…|Restaurar como copia de todos modos…
note.save_history.restoring|Restoring history version…|正在恢复历史版本…|正在還原歷史版本…|履歴バージョンを復元しています…|기록 버전을 복원하는 중…|Restaurando la versión del historial…
note.save_history.retry|Retry|重试|重試|再試行|다시 시도|Reintentar
note.save_history.ticket_exhausted|Could not start history operation because the in-memory ticket is exhausted.|无法启动历史操作，因为内存中的票据已耗尽。|無法啟動歷史操作，因為記憶體中的票據已耗盡。|メモリ内のチケットを使い切ったため、履歴操作を開始できませんでした。|메모리 내 티켓을 모두 사용하여 기록 작업을 시작할 수 없습니다.|No se pudo iniciar la operación del historial porque el ticket en memoria está agotado.
note.save_history.row.version|Version {sequence} · {bytes} bytes · {captured_at_ms} ms|版本 {sequence} · {bytes} 字节 · {captured_at_ms} ms|版本 {sequence} · {bytes} 位元組 · {captured_at_ms} ms|バージョン {sequence} · {bytes} バイト · {captured_at_ms} ms|버전 {sequence} · {bytes}바이트 · {captured_at_ms} ms|Versión {sequence} · {bytes} bytes · {captured_at_ms} ms
note.save_history.row.current_document|Current document|当前文档|目前文件|現在の文書|현재 문서|Documento actual
note.save_history.restore.target_exists|A file already exists at that location. Choose a new name; nothing was overwritten.|该位置已存在文件。请选择新名称；未覆盖任何内容。|該位置已存在檔案。請選擇新名稱；未覆寫任何內容。|その場所にはすでにファイルがあります。新しい名前を選択してください。何も上書きされていません。|해당 위치에 파일이 이미 있습니다. 새 이름을 선택하세요. 아무것도 덮어쓰지 않았습니다.|Ya existe un archivo en esa ubicación. Elige un nombre nuevo; no se sobrescribió nada.
note.save_history.restore.expired|This history version is no longer available; reopen Save history.|此历史版本已不可用；请重新打开保存历史记录。|此歷史版本已無法使用；請重新開啟儲存歷史記錄。|この履歴バージョンは利用できなくなりました。保存履歴を開き直してください。|이 기록 버전은 더 이상 사용할 수 없습니다. 저장 기록을 다시 여세요.|Esta versión del historial ya no está disponible; vuelve a abrir el historial de guardado.
note.save_history.restore.integrity|This history version failed its integrity check and was not restored.|此历史版本未通过完整性检查，未恢复。|此歷史版本未通過完整性檢查，未還原。|この履歴バージョンは整合性チェックに失敗したため、復元されませんでした。|이 기록 버전은 무결성 검사를 통과하지 못해 복원되지 않았습니다.|Esta versión del historial no superó la comprobación de integridad y no se restauró.
note.save_history.restore.cancelled|Restore cancelled; no copy was created.|恢复已取消；未创建副本。|還原已取消；未建立副本。|復元をキャンセルしました。コピーは作成されていません。|복원이 취소되었습니다. 사본이 만들어지지 않았습니다.|Se canceló la restauración; no se creó ninguna copia.
note.save_history.restore.stale|The selected history version or document changed; no copy was created.|所选历史版本或文档已更改；未创建副本。|所選歷史版本或文件已變更；未建立副本。|選択した履歴バージョンまたは文書が変更されました。コピーは作成されていません。|선택한 기록 버전 또는 문서가 변경되었습니다. 사본이 만들어지지 않았습니다.|La versión del historial o el documento seleccionado cambió; no se creó ninguna copia.
note.save_history.restore.create_failed|The copy could not be created. The current file and tab were not changed.|无法创建副本。当前文件和标签页未更改。|無法建立副本。目前檔案和分頁未變更。|コピーを作成できませんでした。現在のファイルとタブは変更されていません。|사본을 만들 수 없습니다. 현재 파일과 탭은 변경되지 않았습니다.|No se pudo crear la copia. El archivo y la pestaña actuales no cambiaron.
note.save_history.restore.too_large|This history version is larger than the current 8 MB copy limit and was not restored.|此历史版本超过当前 8 MB 的副本限制，未恢复。|此歷史版本超過目前 8 MB 的副本限制，未還原。|この履歴バージョンは現在の 8 MB のコピー上限を超えているため、復元されませんでした。|이 기록 버전은 현재 8 MB 사본 한도를 초과하여 복원되지 않았습니다.|Esta versión del historial supera el límite de copia actual de 8 MB y no se restauró.
note.save_history.restore.dialog_failed|The restore dialog is unavailable; no copy was created.|恢复对话框不可用；未创建副本。|還原對話方塊無法使用；未建立副本。|復元ダイアログを利用できません。コピーは作成されていません。|복원 대화 상자를 사용할 수 없습니다. 사본이 만들어지지 않았습니다.|El diálogo de restauración no está disponible; no se creó ninguna copia.
note.save_history.restore.extension|The selected file name must end in .md or .mdx; no copy was created.|所选文件名必须以 .md 或 .mdx 结尾；未创建副本。|所選檔案名稱必須以 .md 或 .mdx 結尾；未建立副本。|選択したファイル名は .md または .mdx で終わる必要があります。コピーは作成されていません。|선택한 파일 이름은 .md 또는 .mdx로 끝나야 합니다. 사본이 만들어지지 않았습니다.|El nombre de archivo seleccionado debe terminar en .md o .mdx; no se creó ninguna copia.
note.save_history.restore.path_invalid|The selected path cannot be used as a new file; no copy was created.|所选路径无法用作新文件；未创建副本。|所選路徑無法用作新檔案；未建立副本。|選択したパスは新しいファイルとして使用できません。コピーは作成されていません。|선택한 경로는 새 파일로 사용할 수 없습니다. 사본이 만들어지지 않았습니다.|La ruta seleccionada no se puede usar como archivo nuevo; no se creó ninguna copia.
note.save_history.restore.readback_mismatch|The copy was created at the selected location, but its contents did not match the selected history version; it was not opened. The copy was kept.|副本已在所选位置创建，但其内容与所选历史版本不匹配；因此未打开。副本已保留。|副本已在所選位置建立，但其內容與所選歷史版本不符；因此未開啟。副本已保留。|コピーは選択した場所に作成されましたが、内容が選択した履歴バージョンと一致しなかったため、開かれませんでした。コピーは保持されています。|사본이 선택한 위치에 만들어졌지만 내용이 선택한 기록 버전과 일치하지 않아 열리지 않았습니다. 사본은 보존되었습니다.|La copia se creó en la ubicación seleccionada, pero su contenido no coincidía con la versión del historial seleccionada; no se abrió. La copia se conservó.
note.save_history.restore.readback_unverified|The copy was created at the selected location, but it could not be verified; it was not opened. The copy was kept.|副本已在所选位置创建，但无法验证；因此未打开。副本已保留。|副本已在所選位置建立，但無法驗證；因此未開啟。副本已保留。|コピーは選択した場所に作成されましたが、確認できなかったため、開かれませんでした。コピーは保持されています。|사본이 선택한 위치에 만들어졌지만 확인할 수 없어 열리지 않았습니다. 사본은 보존되었습니다.|La copia se creó en la ubicación seleccionada, pero no se pudo verificar; no se abrió. La copia se conservó.
note.save_history.restore.open_failed|The copy was created at the selected location, but it could not be opened in a new tab. The copy was kept. The current file and tab were not changed.|副本已在所选位置创建，但无法在新标签页中打开。副本已保留。当前文件和标签页未更改。|副本已在所選位置建立，但無法在新分頁中開啟。副本已保留。目前檔案和分頁未變更。|コピーは選択した場所に作成されましたが、新しいタブで開けませんでした。コピーは保持されています。現在のファイルとタブは変更されていません。|사본이 선택한 위치에 만들어졌지만 새 탭에서 열 수 없었습니다. 사본은 보존되었습니다. 현재 파일과 탭은 변경되지 않았습니다.|La copia se creó en la ubicación seleccionada, pero no se pudo abrir en una pestaña nueva. La copia se conservó. El archivo y la pestaña actuales no cambiaron.
note.save_history.restore.busy|Another file operation is still finishing; no copy was created.|另一个文件操作仍在完成中；未创建副本。|另一個檔案操作仍在完成中；未建立副本。|別のファイル操作がまだ完了していません。コピーは作成されていません。|다른 파일 작업이 아직 끝나지 않았습니다. 사본이 만들어지지 않았습니다.|Otra operación de archivo aún se está terminando; no se creó ninguna copia."#;

const REUSED_TABLE: &str = r#"action.close|Close|关闭|關閉|閉じる|닫기|Cerrar
note.save.reason.lease_busy|Another file operation is still finishing; try again after it returns.|另一个文件操作仍在完成中；请稍后重试。|另一個檔案操作仍在完成中；請稍後重試。|別のファイル操作がまだ完了していません。完了してから再試行してください。|다른 파일 작업이 아직 끝나지 않았습니다. 끝난 후 다시 시도하세요.|Otra operación de archivo aún se está terminando; inténtalo de nuevo cuando termine.
note.input_pending|Finish (Enter) or cancel (Esc) the input method composition first.|请先完成（Enter）或取消（Esc）输入法组合。|請先完成（Enter）或取消（Esc）輸入法組合。|先に入力メソッドの変換を確定（Enter）またはキャンセル（Esc）してください。|먼저 입력기 조합을 완료(Enter)하거나 취소(Esc)하세요.|Primero termina (Enter) o cancela (Esc) la composición del método de entrada."#;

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

fn assert_no_arg_table(table: &str, count: usize, critical_must_be_false: bool) {
    let mut keys = std::collections::BTreeSet::new();
    let mut rows = 0;
    for row in table.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
        if id == MessageId::NoteSaveHistoryVersionRow {
            continue;
        }
        assert!(keys.insert(cells[0]), "duplicate key {}", cells[0]);
        assert!(id.argument_names().is_empty(), "{:?} args", id);
        assert!(!id.plural(), "{:?} plural", id);
        if critical_must_be_false {
            assert!(!id.critical(), "{:?} must be non-critical", id);
        }
        let message = Message::new(id);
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
    assert_eq!(rows, count);
    assert_eq!(keys.len(), count);
}

#[test]
fn note_save_history_copy_is_exact_in_six_locales() {
    assert_no_arg_table(TABLE, 31, true);
    assert_eq!(
        MessageId::ALL
            .iter()
            .filter(|id| id.key().starts_with("note.save_history."))
            .count(),
        32
    );
    let id = id_for_key("note.save_history.row.version");
    assert_eq!(
        id.argument_names(),
        &["sequence", "bytes", "captured_at_ms"]
    );
    assert!(!id.plural());
    assert!(!id.critical());
}

#[test]
fn version_row_renders_exact_copy_in_six_locales() {
    let id = id_for_key("note.save_history.row.version");
    let expected = [
        "Version 1 · 24 bytes · 123 ms",
        "版本 1 · 24 字节 · 123 ms",
        "版本 1 · 24 位元組 · 123 ms",
        "バージョン 1 · 24 バイト · 123 ms",
        "버전 1 · 24바이트 · 123 ms",
        "Versión 1 · 24 bytes · 123 ms",
    ];
    for (locale, copy) in LOCALES.iter().zip(expected) {
        let rendered = resolved(locale)
            .render(&Message::with_texts(
                id,
                &[
                    ("sequence", "1"),
                    ("bytes", "24"),
                    ("captured_at_ms", "123"),
                ],
            ))
            .expect("render version row");
        assert_eq!(rendered, copy, "{locale}");
    }
}

#[test]
fn reused_ids_keep_existing_key_copy_and_metadata() {
    assert_no_arg_table(REUSED_TABLE, 3, false);
    assert!(MessageId::Close.critical());
    assert!(!MessageId::NoteSaveReasonLeaseBusy.critical());
    assert!(!MessageId::NoteInputPending.critical());
    assert_eq!(
        resolved("zh-CN")
            .render(&Message::new(MessageId::Close))
            .unwrap(),
        "关闭"
    );
    assert_eq!(
        resolved("ja")
            .render(&Message::new(MessageId::Close))
            .unwrap(),
        "閉じる"
    );
    assert_eq!(
        resolved("es")
            .render(&Message::new(MessageId::Close))
            .unwrap(),
        "Cerrar"
    );
}

#[test]
fn version_row_bad_arguments_are_rejected_without_panic() {
    let en = resolved("en");
    let id = MessageId::NoteSaveHistoryVersionRow;
    let cases = [
        Message::new(id),
        Message::with_text(id, "sequence", "1"),
        Message::with_texts(id, &[("sequence", "1"), ("bytes", "24")]),
        Message::with_texts(
            id,
            &[("seq", "1"), ("bytes", "24"), ("captured_at_ms", "123")],
        ),
        Message::with_texts(
            id,
            &[
                ("sequence", "1"),
                ("bytes", "24"),
                ("captured_at_ms", "123"),
                ("extra", "x"),
            ],
        ),
        Message {
            id,
            args: vec![
                ("sequence", MessageArg::Text("1".to_owned())),
                ("bytes", MessageArg::Count(24)),
                ("captured_at_ms", MessageArg::Text("123".to_owned())),
            ],
        },
        Message {
            id,
            args: vec![
                ("sequence", MessageArg::Text("1".to_owned())),
                ("bytes", MessageArg::Text("24".to_owned())),
                ("bytes", MessageArg::Text("duplicate".to_owned())),
            ],
        },
    ];
    for message in cases {
        assert_eq!(
            en.render(&message),
            Err(RenderError::Arguments(id)),
            "{message:?}"
        );
    }
    assert!(matches!(
        en.render(&Message::count(id, 1)),
        Err(RenderError::Arguments(found)) if found == id
    ));
}

#[test]
fn version_row_bad_catalog_placeholder_is_rejected() {
    let locale = LanguageTag::parse("en").unwrap();
    let error = Catalog::new(
        locale,
        1,
        &[RawMessage::plain(
            MessageId::NoteSaveHistoryVersionRow,
            "Version {sequence} · {bytes}",
        )],
    )
    .expect_err("missing captured_at_ms placeholder must fail");
    assert_eq!(
        error,
        CatalogError::ArgumentMismatch(MessageId::NoteSaveHistoryVersionRow)
    );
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
fn missing_new_ids_render_unavailable_without_becoming_critical() {
    let locale = LanguageTag::parse("en").unwrap();
    let set = CatalogSet::from_catalogs(vec![
        Catalog::new(locale.clone(), 1, &critical_only_entries()).unwrap(),
    ])
    .unwrap();
    let resolved = set.resolve(&locale).unwrap();
    for row in TABLE.lines() {
        let key = row.split('|').next().unwrap();
        let id = id_for_key(key);
        if id == MessageId::NoteSaveHistoryVersionRow {
            continue;
        }
        assert!(!id.critical(), "{key}");
        assert!(
            resolved.diagnostics().iter().any(|d| matches!(
                d,
                Diagnostic::MissingMessage { id: missing, .. } if *missing == id
            )),
            "{key}"
        );
        assert_eq!(
            resolved.render(&Message::new(id)).unwrap(),
            "[unavailable]",
            "{key}"
        );
    }
    let row_id = MessageId::NoteSaveHistoryVersionRow;
    assert!(!row_id.critical());
    assert!(resolved.diagnostics().iter().any(|d| matches!(
        d,
        Diagnostic::MissingMessage { id: missing, .. } if *missing == row_id
    )));
    assert_eq!(
        resolved
            .render(&Message::with_texts(
                row_id,
                &[
                    ("sequence", "1"),
                    ("bytes", "24"),
                    ("captured_at_ms", "123"),
                ],
            ))
            .unwrap(),
        "[unavailable]"
    );
    let close_entries: Vec<RawMessage> = critical_only_entries()
        .into_iter()
        .filter(|entry| entry.id != MessageId::Close)
        .collect();
    let close_set = CatalogSet::from_catalogs(vec![
        Catalog::new(locale.clone(), 1, &close_entries).unwrap(),
    ])
    .unwrap();
    let close_resolved = close_set.resolve(&locale).unwrap();
    assert_eq!(
        close_resolved.render(&Message::new(MessageId::Close)),
        Err(RenderError::MissingCritical(MessageId::Close))
    );
}
