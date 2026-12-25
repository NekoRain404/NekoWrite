use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageId, RawMessage, RenderError,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"note.save.action|Save…|保存…|儲存…|保存…|저장…|Guardar…
note.save.reason.prompt|Save is unavailable while a close prompt is open.|关闭提示打开时无法保存。|關閉提示開啟時無法儲存。|閉じるプロンプトが開いている間は保存できません。|닫기 프롬프트가 열려 있는 동안에는 저장할 수 없습니다.|No se puede guardar mientras hay un diálogo de cierre abierto.
note.save.reason.open_pending|Save is unavailable while a file selection is in progress.|文件选择进行中时无法保存。|檔案選取進行中時無法儲存。|ファイル選択の進行中は保存できません。|파일 선택이 진행 중일 때는 저장할 수 없습니다.|No se puede guardar mientras hay una selección de archivo en curso.
note.save.reason.copy_pending|Save is unavailable while another file operation is in progress.|另一个文件操作进行中时无法保存。|另一個檔案操作進行中時無法儲存。|別のファイル操作が進行中のため保存できません。|다른 파일 작업이 진행 중일 때는 저장할 수 없습니다.|No se puede guardar mientras otra operación de archivo está en curso.
note.save.reason.save_pending|A save is already in progress.|已有保存正在进行中。|已有儲存正在進行中。|保存はすでに進行中です。|저장이 이미 진행 중입니다.|Ya hay un guardado en curso.
note.save.reason.restore_pending|Saving is unavailable while a restore is in progress.|恢复进行中时无法保存。|還原進行中時無法儲存。|復元が進行中のため保存できません。|복원이 진행 중일 때는 저장할 수 없습니다.|No se puede guardar mientras hay una restauración en curso.
note.save.reason.lease_busy|Another file operation is still finishing; try again after it returns.|另一个文件操作仍在完成中；请稍后重试。|另一個檔案操作仍在完成中；請稍後重試。|別のファイル操作がまだ完了していません。完了してから再試行してください。|다른 파일 작업이 아직 끝나지 않았습니다. 끝난 후 다시 시도하세요.|Otra operación de archivo aún se está terminando; inténtalo de nuevo cuando termine.
note.save.reason.reconciling|Saving is blocked because a previous save result could not be confirmed.|由于无法确认先前的保存结果，保存已被阻止。|由於無法確認先前的儲存結果，儲存已被阻止。|以前の保存結果を確認できないため、保存はブロックされています。|이전 저장 결과를 확인할 수 없어 저장이 차단되었습니다.|El guardado está bloqueado porque no se pudo confirmar un resultado de guardado anterior.
note.save.reason.clean|No unsaved changes.|没有未保存的更改。|沒有未儲存的變更。|未保存の変更はありません。|저장되지 않은 변경 사항이 없습니다.|No hay cambios sin guardar.
note.save.no_baseline|This file cannot be saved because its verified creation baseline is unavailable. Use Save a copy to a new file.|此文件无法保存，因为其经过验证的创建基线不可用。请改用“将副本另存到新文件…”。|此檔案無法儲存，因為其經過驗證的建立基準不可用。請改用「將副本另存到新檔案…」。|検証済みの作成ベースラインが利用できないため、このファイルは保存できません。「コピーを新しいファイルに保存…」を使用してください。|검증된 생성 기준선을 사용할 수 없어 이 파일을 저장할 수 없습니다. '새 파일에 사본 저장…'을 사용하세요.|No se puede guardar este archivo porque su línea base de creación verificada no está disponible. Usa «Guardar una copia en un archivo nuevo…».
note.save.pending|Waiting for a save location…|等待选择保存位置…|等待選取儲存位置…|保存先を待っています…|저장 위치를 선택하세요…|Esperando una ubicación para guardar…
note.save.running|Saving…|正在保存…|正在儲存…|保存しています…|저장 중…|Guardando…
note.save.saved|Saved to the selected file.|已保存到所选文件。|已儲存到所選檔案。|選択したファイルに保存しました。|선택한 파일에 저장했습니다.|Guardado en el archivo seleccionado.
note.save.still_dirty|Saved the captured version; newer edits are still unsaved.|已保存捕获的版本；之后的新编辑仍未保存。|已儲存擷取的版本；之後的新編輯仍未儲存。|取得した時点の内容を保存しました。その後の編集はまだ保存されていません。|캡처한 버전을 저장했지만 이후 편집 내용은 아직 저장되지 않았습니다.|Se guardó la versión capturada; las ediciones posteriores siguen sin guardarse.
note.save.cancelled|Save cancelled; no file was written.|已取消保存；未写入文件。|已取消儲存；未寫入檔案。|保存をキャンセルしました。ファイルは書き込まれていません。|저장을 취소했으며 파일을 쓰지 않았습니다.|Se canceló el guardado; no se escribió ningún archivo.
note.save.error.format_mismatch|The selected file name does not match this document's format; no file was written.|所选文件名与此文档的格式不匹配；未写入文件。|所選檔案名稱與此文件的格式不相符；未寫入檔案。|選択したファイル名はこの文書の形式と一致しません。ファイルは書き込まれていません。|선택한 파일 이름이 이 문서의 형식과 일치하지 않으며 파일을 쓰지 않았습니다.|El nombre del archivo seleccionado no coincide con el formato de este documento; no se escribió ningún archivo.
note.save.error.too_large|The note is larger than the 8 MiB save limit; no file was written.|笔记超过 8 MiB 的保存上限；未写入文件。|筆記超過 8 MiB 的儲存上限；未寫入檔案。|ノートが 8 MiB の保存上限を超えています。ファイルは書き込まれていません。|노트가 8 MiB 저장 한도를 초과합니다. 파일이 작성되지 않았습니다.|La nota supera el límite de guardado de 8 MiB; no se escribió ningún archivo.
note.save.error.os_error|The file could not be saved because of an operating-system error; no file was created.|由于操作系统错误，无法保存文件；未创建文件。|由於作業系統錯誤，無法儲存檔案；未建立檔案。|オペレーティング システムのエラーのためファイルを保存できませんでした。ファイルは作成されていません。|운영 체제 오류로 인해 파일을 저장할 수 없었습니다. 파일이 생성되지 않았습니다.|No se pudo guardar el archivo por un error del sistema operativo; no se creó ningún archivo.
note.save.error.cancelled_prepublish|Saving was cancelled before the file was created; no file was written.|在文件创建前已取消保存；未写入文件。|在檔案建立前已取消儲存；未寫入檔案。|ファイルが作成される前に保存がキャンセルされました。ファイルは書き込まれていません。|파일이 생성되기 전에 저장이 취소되었습니다. 파일이 작성되지 않았습니다.|Se canceló el guardado antes de crear el archivo; no se escribió ningún archivo.
note.save.error.not_published|The file could not be saved; no file was created.|无法保存文件；未创建文件。|無法儲存檔案；未建立檔案。|ファイルを保存できませんでした。ファイルは作成されていません。|파일을 저장할 수 없었습니다. 파일이 생성되지 않았습니다.|No se pudo guardar el archivo; no se creó ningún archivo.
note.save.error.state_changed|The save was not started because the tab or window changed; no file was written.|由于标签页或窗口已更改，保存未启动；未写入文件。|由於分頁或視窗已變更，儲存未啟動；未寫入檔案。|タブまたはウィンドウが変わったため、保存は開始されませんでした。ファイルは書き込まれていません。|탭 또는 창이 바뀌어 저장이 시작되지 않았습니다. 파일이 작성되지 않았습니다.|El guardado no se inició porque cambió la pestaña o la ventana; no se escribió ningún archivo.
note.save.error.busy|Another file operation is still finishing; no file was written.|另一个文件操作仍在完成中；未写入文件。|另一個檔案操作仍在完成中；未寫入檔案。|別のファイル操作がまだ完了していません。ファイルは書き込まれていません。|다른 파일 작업이 아직 끝나지 않았습니다. 파일이 작성되지 않았습니다.|Otra operación de archivo aún se está terminando; no se escribió ningún archivo.
note.save.error.ticket_exhausted|Could not start saving because the in-memory ticket is exhausted; no file was written.|无法开始保存，因为内存票据已耗尽；未写入文件。|無法開始儲存，因為記憶體票券已耗盡；未寫入檔案。|メモリ内のチケットを使い切ったため、保存を開始できませんでした。ファイルは書き込まれていません。|메모리 티켓을 모두 사용하여 저장을 시작할 수 없었습니다. 파일이 작성되지 않았습니다.|No se pudo iniciar el guardado porque el ticket en memoria está agotado; no se escribió ningún archivo.
note.save.error.start_failed|The save could not be started; no file was written.|无法开始保存；未写入文件。|無法開始儲存；未寫入檔案。|保存を開始できなかったため、ファイルは書き込まれていません。|저장을 시작할 수 없어 파일을 쓰지 않았습니다.|No se pudo iniciar el guardado; no se escribió ningún archivo.
note.save.error.unknown|The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.|无法确认保存结果；所选文件可能已创建，也可能没有。由于结果未知，保存和关闭已被阻止。|無法確認儲存結果；所選檔案可能已建立，也可能沒有。由於結果未知，儲存與關閉已被阻止。|保存結果を確認できません。選択したファイルが作成されたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 결과를 확인할 수 없습니다. 선택한 파일이 생성되었을 수도 있고 아닐 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|No se pudo confirmar el guardado; es posible que el archivo se haya creado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.
note.save.error.worker_panic|The save worker stopped unexpectedly. The file may or may not have been created; saving and closing are blocked because the result is unknown.|保存工作线程意外停止。文件可能已创建，也可能没有；由于结果未知，保存和关闭已被阻止。|儲存工作執行緒意外停止。檔案可能已建立，也可能沒有；由於結果未知，儲存與關閉已被阻止。|保存ワーカーが予期せず停止しました。ファイルが作成されたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 작업자가 예기치 않게 중지되었습니다. 파일이 생성되었을 수도 있고 아닐 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|El proceso de guardado se detuvo inesperadamente. Es posible que el archivo se haya creado o no; guardar y cerrar están bloqueados porque el resultado es desconocido.
note.save.error.stale|The save result could not be applied because the tab state changed; the file may or may not have been created. Check it before retrying.|由于标签页状态已更改，无法应用保存结果；文件可能已创建，也可能没有。重试前请检查。|由於分頁狀態已變更，無法套用儲存結果；檔案可能已建立，也可能沒有。重試前請檢查。|タブの状態が変わったため保存結果を反映できませんでした。ファイルが作成されたかどうかは不明です。再試行する前に確認してください。|탭 상태가 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 생성되었을 수도 있고 아닐 수도 있습니다. 다시 시도하기 전에 확인하세요.|No se pudo aplicar el resultado del guardado porque cambió el estado de la pestaña; es posible que el archivo se haya creado o no. Comprueba antes de reintentar.
note.save.bound_busy|Another file operation is still finishing; nothing was overwritten.|另一个文件操作仍在完成中；未覆盖任何内容。|另一個檔案操作仍在完成中；未覆寫任何內容。|別のファイル操作がまだ完了していません。何も上書きされていません。|다른 파일 작업이 아직 끝나지 않았습니다. 아무것도 덮어쓰지 않았습니다.|Otra operación de archivo aún se está terminando; no se sobrescribió nada.
note.save.bound_start_failed|The file check could not be started; nothing was overwritten.|无法开始文件检查；未覆盖任何内容。|無法開始檔案檢查；未覆寫任何內容。|ファイル確認を開始できませんでした。何も上書きされていません。|파일 확인을 시작할 수 없었으며 아무것도 덮어쓰지 않았습니다.|No se pudo iniciar la comprobación del archivo; no se sobrescribió nada.
note.save.replace.saved|Saved to the file.|已保存到文件。|已儲存到檔案。|ファイルに保存しました。|파일에 저장했습니다.|Guardado en el archivo.
note.save.replace.changed|The file or its folder changed on disk since it was last saved; nothing was overwritten. Use Save a copy to keep your version.|自上次保存后，文件或其文件夹已在磁盘上发生变化；未覆盖任何内容。请使用“将副本另存到新文件…”以保留你的版本。|自上次儲存後，檔案或其資料夾已在磁碟上變更；未覆寫任何內容。請使用「將副本另存到新檔案…」以保留你的版本。|前回保存してからファイルまたはそのフォルダーがディスク上で変更されています。何も上書きされていません。あなたの版を残すには「コピーを新しいファイルに保存…」を使用してください。|마지막 저장 이후 디스크에서 파일 또는 폴더가 변경되었습니다. 아무것도 덮어쓰지 않았습니다. 현재 버전을 보존하려면 '새 파일에 사본 저장…'을 사용하세요.|El archivo o su carpeta cambió en disco desde la última vez que se guardó; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…» para conservar tu versión.
note.save.replace.missing|The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.|已保存的文件已不存在；未覆盖任何内容。请使用“将副本另存到新文件…”创建新文件。|已儲存的檔案已不存在；未覆寫任何內容。請使用「將副本另存到新檔案…」建立新檔案。|保存されたファイルはもう存在しません。何も上書きされていません。新しいファイルを作成するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일이 더 이상 존재하지 않습니다. 아무것도 덮어쓰지 않았습니다. 새 파일을 만들려면 '새 파일에 사본 저장…'을 사용하세요.|El archivo guardado ya no existe; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…» para crear un archivo nuevo.
note.save.replace.unsafe|The saved file is not a safe single-link regular file owned by you; nothing was overwritten. Use Save a copy to a new file.|已保存的文件不是归你所有的安全单链接常规文件；未覆盖任何内容。请使用“将副本另存到新文件…”。|已儲存的檔案不是歸你所有的安全單一連結一般檔案；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたファイルはあなたが所有する安全な単一リンクの通常ファイルではありません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일이 사용자가 소유한 안전한 단일 링크 일반 파일이 아닙니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|El archivo guardado no es un archivo regular seguro de un solo enlace propiedad tuyo; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.unsafe_metadata|The saved file's permissions, ownership, ACL, or extended attributes cannot be preserved safely; nothing was overwritten. Use Save a copy to a new file.|无法安全保留已保存文件的权限、所有权、ACL 或扩展属性；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法安全保留已儲存檔案的權限、所有權、ACL 或擴充屬性；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたファイルのアクセス許可、所有権、ACL、拡張属性を安全に保持できません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일의 권한, 소유권, ACL 또는 확장 속성을 안전하게 보존할 수 없습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pueden conservar de forma segura los permisos, la propiedad, las ACL o los atributos extendidos del archivo guardado; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.unsafe_parent|The saved file's folder is not safe for atomic replacement; nothing was overwritten. Use Save a copy to a new file.|已保存文件的文件夹不适合安全原子替换；未覆盖任何内容。请使用“将副本另存到新文件…”。|已儲存檔案的資料夾不適合安全原子替換；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたファイルのフォルダーは安全なアトミック置換に適していません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일의 폴더가 안전한 원자적 교체에 적합하지 않습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|La carpeta del archivo guardado no es segura para un reemplazo atómico; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.parent_missing|The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to create a new file.|已保存文件的文件夹已不存在；未覆盖任何内容。请使用“将副本另存到新文件…”创建新文件。|已儲存檔案的資料夾已不存在；未覆寫任何內容。請使用「將副本另存到新檔案…」建立新檔案。|保存されたファイルのフォルダーはもう存在しません。何も上書きされていません。新しいファイルを作成するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일의 폴더가 더 이상 존재하지 않습니다. 아무것도 덮어쓰지 않았습니다. 새 파일을 만들려면 '새 파일에 사본 저장…'을 사용하세요.|La carpeta del archivo guardado ya no existe; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…» para crear un archivo nuevo.
note.save.replace.parent_not_directory|The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to create a new file.|已保存文件的父级不是目录；未覆盖任何内容。请使用“将副本另存到新文件…”创建新文件。|已儲存檔案的父層不是目錄；未覆寫任何內容。請使用「將副本另存到新檔案…」建立新檔案。|保存されたファイルの親がディレクトリではありません。何も上書きされていません。新しいファイルを作成するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일의 상위 항목이 디렉터리가 아닙니다. 아무것도 덮어쓰지 않았습니다. 새 파일을 만들려면 '새 파일에 사본 저장…'을 사용하세요.|El elemento padre del archivo guardado no es un directorio; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…» para crear un archivo nuevo.
note.save.replace.unsafe_path|The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.|已保存的路径包含符号链接；未跟随该链接，也未覆盖任何内容。请使用“将副本另存到新文件…”。|已儲存的路徑包含符號連結；未跟隨該連結，也未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたパスにシンボリック リンクが含まれています。たどらず、何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 경로에 심볼릭 링크가 포함되어 있습니다. 링크를 따르지 않았고 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|La ruta guardada contiene un enlace simbólico; no se siguió y no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.permission|The saved file or its folder could not be written: permission denied; nothing was overwritten. Use Save a copy to a new file.|无法写入已保存的文件或其文件夹：权限被拒绝；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法寫入已儲存的檔案或其資料夾：權限遭拒；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたファイルまたはそのフォルダーに書き込めませんでした（アクセス許可が拒否されました）。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일 또는 폴더에 쓸 수 없었습니다(권한 거부). 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo escribir en el archivo guardado ni en su carpeta: permiso denegado; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.unsupported|Safe replacement is not supported for this file or filesystem; nothing was overwritten. Use Save a copy to a new file.|此文件或文件系统不支持安全替换；未覆盖任何内容。请使用“将副本另存到新文件…”。|此檔案或檔案系統不支援安全替換；未覆寫任何內容。請使用「將副本另存到新檔案…」。|このファイルまたはファイルシステムでは安全な置換はサポートされていません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|이 파일 또는 파일 시스템에서는 안전한 교체가 지원되지 않습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|El reemplazo seguro no es compatible con este archivo o sistema de archivos; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.recovery_failed|The current version could not be preserved for safe replacement; nothing was overwritten. Use Save a copy to a new file.|无法为安全替换保留当前版本；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法為安全替換保留目前版本；未覆寫任何內容。請使用「將副本另存到新檔案…」。|安全な置換のために現在のバージョンを保持できませんでした。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|안전한 교체를 위해 현재 버전을 보존할 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo conservar la versión actual para el reemplazo seguro; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.stage_failed|The new version could not be prepared for safe replacement; nothing was overwritten. Use Save a copy to a new file.|无法为安全替换准备新版本；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法為安全替換準備新版本；未覆寫任何內容。請使用「將副本另存到新檔案…」。|安全な置換のために新しいバージョンを準備できませんでした。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|안전한 교체를 위해 새 버전을 준비할 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo preparar la nueva versión para el reemplazo seguro; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.failed|The file could not be saved because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.|由于操作系统错误，无法保存文件；未覆盖任何内容。请使用“将副本另存到新文件…”。|由於作業系統錯誤，無法儲存檔案；未覆寫任何內容。請使用「將副本另存到新檔案…」。|オペレーティング システムのエラーのためファイルを保存できませんでした。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|운영 체제 오류로 파일을 저장할 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo guardar el archivo por un error del sistema operativo; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.too_large|The note is larger than the 8 MiB save limit; nothing was overwritten. Use Save a copy to a new file.|笔记超过 8 MiB 的保存上限；未覆盖任何内容。请使用“将副本另存到新文件…”。|筆記超過 8 MiB 的儲存上限；未覆寫任何內容。請使用「將副本另存到新檔案…」。|ノートが 8 MiB の保存上限を超えています。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|노트가 8 MiB 저장 한도를 초과했습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|La nota supera el límite de guardado de 8 MiB; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.ticket_exhausted|Could not start saving because the in-memory ticket is exhausted; nothing was overwritten. Use Save a copy to a new file.|无法开始保存，因为内存票据已耗尽；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法開始儲存，因為記憶體票券已耗盡；未覆寫任何內容。請使用「將副本另存到新檔案…」。|メモリ内のチケットを使い切ったため、保存を開始できませんでした。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|메모리 티켓을 모두 사용하여 저장을 시작할 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo iniciar el guardado porque el ticket en memoria está agotado; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.cancelled|Saving was cancelled before the file was replaced; nothing was overwritten.|在替换文件前已取消保存；未覆盖任何内容。|在替換檔案前已取消儲存；未覆寫任何內容。|ファイルが置き換えられる前に保存がキャンセルされました。何も上書きされていません。|파일이 바뀌기 전에 저장이 취소되었습니다. 아무것도 덮어쓰지 않았습니다.|Se canceló el guardado antes de reemplazar el archivo; no se sobrescribió nada.
note.save.replace.unknown|The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown. The previous version is retained for reconciliation and is not shown as a confirmed backup.|无法确认保存结果；文件可能已被替换，也可能没有。由于结果未知，保存和关闭已被阻止。先前版本已保留用于未确认结果，不会显示为已确认备份。|無法確認儲存結果；檔案可能已被替換，也可能沒有。由於結果未知，儲存與關閉已被阻止。先前的版本已保留用於未確認結果，不會顯示為已確認備份。|保存結果を確認できません。ファイルが置き換えられたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。以前のバージョンは照合のために保持されており、確認済みのバックアップとしては表示されません。|저장 결과를 확인할 수 없습니다. 파일이 바뀌었을 수도 있고 아닐 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다. 이전 버전은 조정을 위해 보존되며 확인된 백업으로 표시되지 않습니다.|No se pudo confirmar el guardado; es posible que el archivo se haya reemplazado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido. La versión anterior se conserva para la reconciliación y no se muestra como una copia de seguridad confirmada.
note.save.replace.worker_panic|The save worker stopped unexpectedly. The file may or may not have been replaced; saving and closing are blocked because the result is unknown.|保存工作线程意外停止。文件可能已被替换，也可能没有；由于结果未知，保存和关闭已被阻止。|儲存工作執行緒意外停止。檔案可能已被替換，也可能沒有；由於結果未知，儲存與關閉已被阻止。|保存ワーカーが予期せず停止しました。ファイルが置き換えられたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 작업자가 예기치 않게 중지되었습니다. 파일이 바뀌었을 수도 있고 아닐 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|El proceso de guardado se detuvo inesperadamente. Es posible que el archivo se haya reemplazado o no; guardar y cerrar están bloqueados porque el resultado es desconocido.
note.save.replace.unknown_no_history|The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.|无法确认保存结果；文件可能已被替换，也可能没有。由于结果未知，保存和关闭已被阻止。|無法確認儲存結果；檔案可能已被替換，也可能沒有。由於結果未知，儲存與關閉已被阻止。|保存結果を確認できません。ファイルが置き換えられたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。|저장 결과를 확인할 수 없습니다. 파일이 바뀌었을 수도 있고 아닐 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.|No se pudo confirmar el guardado; es posible que el archivo se haya reemplazado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.
note.save.replace.stale|The save result could not be applied because the tab state changed; the file may or may not have been replaced.|由于标签页状态已更改，无法应用保存结果；文件可能已被替换，也可能没有。|由於分頁狀態已變更，無法套用儲存結果；檔案可能已被替換，也可能沒有。|タブの状態が変わったため保存結果を反映できませんでした。ファイルが置き換えられたかどうかは不明です。|탭 상태가 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 바뀌었을 수도 있고 아닐 수도 있습니다.|No se pudo aplicar el resultado del guardado porque cambió el estado de la pestaña; es posible que el archivo se haya reemplazado o no.
note.save.replace.replaced_stale|The file was replaced, but the tab changed before the save could be applied; this tab was not marked saved.|文件已被替换，但在应用保存结果前标签页已变化；此标签页未标记为已保存。|檔案已被替換，但在套用儲存結果前分頁已變更；此分頁未標記為已儲存。|ファイルは置き換えられましたが、保存結果を反映する前にタブが変わりました。このタブは保存済みとして記録されていません。|파일은 바뀌었지만 저장 결과를 적용하기 전에 탭이 변경되었습니다. 이 탭은 저장됨으로 표시되지 않았습니다.|El archivo se reemplazó, pero la pestaña cambió antes de aplicar el guardado; esta pestaña no se marcó como guardada.
note.save.replace.history_unavailable|The file was not overwritten because the previous version could not be saved to history. Nothing was changed.|由于无法将先前版本保存到历史记录，文件未被覆盖。未更改任何内容。|由於無法將先前的版本儲存到歷史記錄，檔案未被覆寫。未變更任何內容。|以前のバージョンを履歴に保存できなかったため、ファイルは上書きされていません。何も変更されていません。|이전 버전을 기록에 저장할 수 없어 파일을 덮어쓰지 않았습니다. 아무것도 변경되지 않았습니다.|No se sobrescribió el archivo porque la versión anterior no se pudo guardar en el historial. No cambió nada.
note.save.replace.history_too_large|The previous version is larger than the 20 MB history limit, so the file was not overwritten. No history version was saved.|先前版本超过 20 MB 的历史记录上限，因此文件未被覆盖。未保存任何历史版本。|先前的版本超過 20 MB 的歷史記錄上限，因此檔案未被覆寫。未儲存任何歷史版本。|以前のバージョンが履歴の 20 MB 上限を超えているため、ファイルは上書きされていません。履歴バージョンは保存されていません。|이전 버전이 기록의 20 MB 한도를 초과하여 파일을 덮어쓰지 않았습니다. 기록 버전을 저장하지 않았습니다.|La versión anterior supera el límite de 20 MB del historial, por lo que no se sobrescribió el archivo. No se guardó ninguna versión del historial.
note.save.replace.history_pending_warning|The file was replaced, but the previous version could not be confirmed in history yet. It is retained for reconciliation and is not shown as a confirmed backup.|文件已被替换，但先前版本尚未能在历史记录中确认。它已保留用于未确认结果，不会显示为已确认备份。|檔案已被替換，但先前的版本尚未能在歷史記錄中確認。它已保留用於未確認結果，不會顯示為已確認備份。|ファイルは置き換えられましたが、以前のバージョンはまだ履歴で確認できていません。照合のために保持されており、確認済みのバックアップとしては表示されません。|파일은 바뀌었지만 이전 버전을 아직 기록에서 확인할 수 없습니다. 조정을 위해 보존되며 확인된 백업으로 표시되지 않습니다.|El archivo se reemplazó, pero la versión anterior aún no se pudo confirmar en el historial. Se conserva para la reconciliación y no se muestra como una copia de seguridad confirmada.
note.save.replace.prune_deferred_warning|The file was replaced and the history version was confirmed, but older history versions could not be pruned yet. They are still retained.|文件已被替换且历史版本已确认，但较旧的历史版本尚未能清理。它们仍被保留。|檔案已被替換且歷史版本已確認，但較舊的歷史版本尚未能清理。它們仍被保留。|ファイルは置き換えられ、履歴バージョンも確認されましたが、古い履歴バージョンはまだ削除できていません。それらは引き続き保持されています。|파일은 바뀌었고 기록 버전도 확인되었지만 오래된 기록 버전은 아직 정리할 수 없습니다. 여전히 보존되어 있습니다.|El archivo se reemplazó y la versión del historial se confirmó, pero las versiones más antiguas del historial aún no se pudieron eliminar. Siguen conservándose.
note.save.replace.preflight.unsafe|The saved path is not a safe single-link regular file; nothing was overwritten. Use Save a copy to a new file.|已保存的路径不是安全的单链接常规文件；未覆盖任何内容。请使用“将副本另存到新文件…”。|已儲存的路徑不是安全的單一連結一般檔案；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたパスは安全な単一リンクの通常ファイルではありません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 경로가 안전한 단일 링크 일반 파일이 아닙니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|La ruta guardada no es un archivo regular seguro de un solo enlace; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.preflight.permission|The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.|无法检查已保存的文件：权限被拒绝；未覆盖任何内容。请使用“将副本另存到新文件…”。|無法檢查已儲存的檔案：權限遭拒；未覆寫任何內容。請使用「將副本另存到新檔案…」。|保存されたファイルを確認できませんでした（アクセス許可が拒否されました）。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|저장된 파일을 확인할 수 없었습니다(권한 거부). 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo comprobar el archivo guardado: permiso denegado; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.preflight.unsupported|Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.|此环境不支持安全检查文件；未覆盖任何内容。请使用“将副本另存到新文件…”。|此環境不支援安全檢查檔案；未覆寫任何內容。請使用「將副本另存到新檔案…」。|このファイルを安全に確認することはここではサポートされていません。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|여기에서는 이 파일을 안전하게 확인하는 것이 지원되지 않습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|Comprobar este archivo de forma segura no es compatible aquí; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.save.replace.preflight.os_error|The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.|由于操作系统错误，无法检查已保存的文件；未覆盖任何内容。请使用“将副本另存到新文件…”。|由於作業系統錯誤，無法檢查已儲存的檔案；未覆寫任何內容。請使用「將副本另存到新檔案…」。|オペレーティング システムのエラーのため、保存されたファイルを確認できませんでした。何も上書きされていません。新しいファイルに保存するには「コピーを新しいファイルに保存…」を使用してください。|운영 체제 오류로 저장된 파일을 확인할 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 새 파일에 저장하려면 '새 파일에 사본 저장…'을 사용하세요.|No se pudo comprobar el archivo guardado por un error del sistema operativo; no se sobrescribió nada. Usa «Guardar una copia en un archivo nuevo…».
note.close.save_reason.targetless|Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.|从关闭提示保存尚未接通；请取消并使用“保存”，或使用“另存为副本…”。|從關閉提示儲存尚未接通；請取消並使用「儲存」，或使用「另存為副本…」。|閉じるプロンプトからの保存はまだ接続されていません。キャンセルして「保存」を使用するか、「コピーを保存…」を使用してください。|닫기 프롬프트에서 저장하는 기능은 아직 연결되지 않았습니다. 취소하고 '저장'을 사용하거나 '사본 저장…'을 사용하세요.|Guardar desde el diálogo de cierre aún no está conectado; cancela y usa «Guardar», o usa «Guardar una copia…».
note.close.save_reason.bound|Saving changes to an existing file is not available from the close prompt; use Save a copy.|无法从关闭提示保存对现有文件的更改；请使用“另存为副本…”。|無法從關閉提示儲存對現有檔案的變更；請使用「另存為副本…」。|閉じるプロンプトから既存ファイルへの変更を保存することはできません。「コピーを保存…」を使用してください。|닫기 프롬프트에서 기존 파일에 대한 변경 사항을 저장할 수 없습니다. '사본 저장…'을 사용하세요.|No se pueden guardar cambios en un archivo existente desde el diálogo de cierre; usa «Guardar una copia…».
note.close.blocked.save_in_flight|Close cannot complete while a save is in progress; wait for the save to finish.|保存进行中时无法完成关闭；请等待保存完成。|儲存進行中時無法完成關閉；請等待儲存完成。|保存が進行中のため閉じられません。保存が完了するまで待ってください。|저장이 진행 중인 동안에는 닫기를 완료할 수 없습니다. 저장이 끝날 때까지 기다리세요.|No se puede cerrar mientras hay un guardado en curso; espera a que termine el guardado.
note.close.blocked.reconcile|Close cannot complete because a previous save result could not be confirmed; nothing was discarded.|由于无法确认先前的保存结果，无法完成关闭；未丢弃任何内容。|由於無法確認先前的儲存結果，無法完成關閉；未捨棄任何內容。|以前の保存結果を確認できないため閉じられません。何も破棄されていません。|이전 저장 결과를 확인할 수 없어 닫기를 완료할 수 없습니다. 아무것도 버리지 않았습니다.|No se puede cerrar porque no se pudo confirmar un resultado de guardado anterior; no se descartó nada.
note.close.blocked.changed|Close cannot complete: the document changed while the prompt was open. Nothing was discarded.|无法完成关闭：提示打开期间文档已更改。未丢弃任何内容。|無法完成關閉：提示開啟期間文件已變更。未捨棄任何內容。|閉じられません。プロンプトが開いている間に文書が変更されました。何も破棄されていません。|닫기를 완료할 수 없습니다. 프롬프트가 열려 있는 동안 문서가 변경되었습니다. 아무것도 버리지 않았습니다.|No se puede cerrar: el documento cambió mientras el diálogo estaba abierto. No se descartó nada.
note.close.blocked.window_changed|Close cannot complete: the window changed while the prompt was open. Nothing was discarded.|无法完成关闭：提示打开期间窗口已更改。未丢弃任何内容。|無法完成關閉：提示開啟期間視窗已變更。未捨棄任何內容。|閉じられません。プロンプトが開いている間にウィンドウが変更されました。何も破棄されていません。|닫기를 완료할 수 없습니다. 프롬프트가 열려 있는 동안 창이 변경되었습니다. 아무것도 버리지 않았습니다.|No se puede cerrar: la ventana cambió mientras el diálogo estaba abierto. No se descartó nada.
note.close.blocked.other|Close cannot complete: nothing was discarded.|无法完成关闭：未丢弃任何内容。|無法完成關閉：未捨棄任何內容。|閉じられません。何も破棄されていません。|닫기를 완료할 수 없습니다. 아무것도 버리지 않았습니다.|No se puede cerrar: no se descartó nada.
note.close.blocked.restore|Close cannot complete while a history restore is in progress; wait for it to finish.|历史记录恢复进行中时无法完成关闭；请等待恢复完成。|歷史記錄還原進行中時無法完成關閉；請等待還原完成。|履歴の復元が進行中のため閉じられません。復元が完了するまで待ってください。|기록 복원이 진행 중인 동안에는 닫기를 완료할 수 없습니다. 복원이 끝날 때까지 기다리세요.|No se puede cerrar mientras hay una restauración del historial en curso; espera a que termine.
note.close.stale|That close prompt is no longer current; the current prompt stays open.|该关闭提示已不再是最新的；当前提示保持打开。|該關閉提示已不再是最新的；目前提示保持開啟。|その閉じるプロンプトは現在のものではありません。現在のプロンプトは開いたままです。|해당 닫기 프롬프트는 더 이상 최신이 아닙니다. 현재 프롬프트는 열린 상태로 유지됩니다.|Ese diálogo de cierre ya no está vigente; el diálogo actual permanece abierto."#;

const REUSED_TABLE: &str = r#"note.command.save|Save|保存|儲存|保存|저장|Guardar
note.close.save_disabled|Save (disabled)|保存（不可用）|儲存（無法使用）|保存（使用不可）|저장(사용 안 함)|Guardar (desactivado)
note.input_pending|Finish (Enter) or cancel (Esc) the input method composition first.|请先完成（Enter）或取消（Esc）输入法组合。|請先完成（Enter）或取消（Esc）輸入法組合。|先に入力メソッドの変換を確定（Enter）またはキャンセル（Esc）してください。|먼저 입력기 조합을 완료(Enter)하거나 취소(Esc)하세요.|Primero termina (Enter) o cancela (Esc) la composición del método de entrada.
trash.busy|A recycle-bin operation is still finishing; try again.|回收站操作仍在完成中；请重试。|回收站操作仍在完成中；請重試。|ごみ箱の操作がまだ完了していません。再試行してください。|휴지통 작업이 아직 끝나지 않았습니다. 다시 시도하세요.|Hay una operación de la papelera en curso; inténtelo de nuevo.
note.save_copy.dialog_unavailable|The save dialog is unavailable; no file was written.|保存对话框不可用；未写入文件。|儲存對話方塊無法使用；未寫入檔案。|保存ダイアログを使用できません。ファイルは書き込まれていません。|저장 대화상자를 사용할 수 없습니다. 파일이 작성되지 않았습니다.|El diálogo de guardado no está disponible; no se escribió ningún archivo.
note.save_copy.path_invalid|The selected path cannot be used as a new file; no file was written.|所选路径不能用作新文件；未写入文件。|所選路徑無法作為新檔案使用；未寫入檔案。|選択したパスは新しいファイルとして使用できません。ファイルは書き込まれていません。|선택한 경로를 새 파일로 사용할 수 없습니다. 파일이 작성되지 않았습니다.|La ruta seleccionada no se puede usar como archivo nuevo; no se escribió ningún archivo.
note.save_copy.extension|The selected file name must end in .md or .mdx; no file was written.|所选文件名必须以 .md 或 .mdx 结尾；未写入文件。|所選檔名必須以 .md 或 .mdx 結尾；未寫入檔案。|選択したファイル名は .md または .mdx で終わる必要があります。ファイルは書き込まれていません。|선택한 파일 이름은 .md 또는 .mdx로 끝나야 합니다. 파일이 작성되지 않았습니다.|El nombre del archivo seleccionado debe terminar en .md o .mdx; no se escribió ningún archivo.
note.save_copy.exists|The selected file already exists; nothing was overwritten.|所选文件已存在；未覆盖任何内容。|所選檔案已存在；未覆寫任何內容。|選択したファイルはすでに存在します。何も上書きされていません。|선택한 파일이 이미 있습니다. 아무것도 덮어쓰지 않았습니다.|El archivo seleccionado ya existe; no se sobrescribió nada.
note.save_copy.conflict|The selected path could not be safely used as a new file; nothing was overwritten or written.|所选路径无法安全地用作新文件；未覆盖或写入任何内容。|所選路徑無法安全地作為新檔案使用；未覆寫或寫入任何內容。|選択したパスを新しいファイルとして安全に使用できません。何も上書きまたは書き込みされていません。|선택한 경로를 새 파일로 안전하게 사용할 수 없습니다. 아무것도 덮어쓰거나 작성하지 않았습니다.|La ruta seleccionada no se pudo usar de forma segura como archivo nuevo; no se sobrescribió ni escribió nada.
note.save_copy.parent_missing|The selected file's folder no longer exists; no file was written.|所选文件所在的文件夹已不存在；未写入文件。|所選檔案所在的資料夾已不存在；未寫入檔案。|選択したファイルのフォルダーはもう存在しません。ファイルは書き込まれていません。|선택한 파일의 폴더가 더 이상 존재하지 않습니다. 파일이 작성되지 않았습니다.|La carpeta del archivo seleccionado ya no existe; no se escribió ningún archivo.
note.save_copy.parent_not_directory|The selected file's parent is not a directory; no file was written.|所选文件的父级不是目录；未写入文件。|所選檔案的父層不是目錄；未寫入檔案。|選択したファイルの親がディレクトリではありません。ファイルは書き込まれていません。|선택한 파일의 상위 항목이 디렉터리가 아닙니다. 파일이 작성되지 않았습니다.|El elemento padre del archivo seleccionado no es un directorio; no se escribió ningún archivo.
note.save_copy.symlink|The selected path is a symlink or contains a symlink; it was not followed and no file was written.|所选路径是符号链接或包含符号链接；未跟随该链接，也未写入文件。|所選路徑是符號連結或包含符號連結；未跟隨該連結，也未寫入檔案。|選択したパスはシンボリック リンク、またはシンボリック リンクを含んでいます。たどらず、ファイルも書き込まれていません。|선택한 경로는 심볼릭 링크이거나 심볼릭 링크를 포함합니다. 따르지 않았고 파일도 작성되지 않았습니다.|La ruta seleccionada es un enlace simbólico o contiene uno; no se siguió y no se escribió ningún archivo.
note.save_copy.permission|The selected folder could not be written: permission denied; no file was written.|无法写入所选文件夹：权限被拒绝；未写入文件。|無法寫入所選資料夾：權限遭拒；未寫入檔案。|選択したフォルダーに書き込めませんでした（アクセス許可が拒否されました）。ファイルは書き込まれていません。|선택한 폴더에 쓸 수 없었습니다(권한 거부). 파일이 작성되지 않았습니다.|No se pudo escribir en la carpeta seleccionada: permiso denegado; no se escribió ningún archivo.
note.save_copy.unsupported|The required safe create-only open is not supported here; no fallback was attempted and no file was written.|此环境不支持所需的安全仅创建打开方式；未尝试回退，也未写入文件。|此環境不支援所需的安全僅建立開啟方式；未嘗試退回方案，也未寫入檔案。|必要な安全な作成専用オープンはここではサポートされていません。フォールバックは試さず、ファイルも書き込まれていません。|필요한 안전한 생성 전용 열기가 여기에서 지원되지 않습니다. 대체 방법을 시도하지 않았고 파일도 작성되지 않았습니다.|La apertura segura de solo creación requerida no es compatible aquí; no se intentó ninguna alternativa y no se escribió ningún archivo."#;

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

fn assert_table(table: &str, count: usize, critical_must_be_false: bool) {
    let mut keys = std::collections::BTreeSet::new();
    let mut rows = 0;
    for row in table.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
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
fn note_save_copy_is_exact_in_six_locales() {
    assert_table(TABLE, 68, true);
}

#[test]
fn reused_ids_keep_existing_key_copy_and_metadata() {
    assert_table(REUSED_TABLE, 14, true);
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
        en.render(&Message::count(MessageId::NoteSaveAction, 1)),
        Err(RenderError::Arguments(MessageId::NoteSaveAction))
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
    assert_eq!(
        resolved
            .render(&Message::new(MessageId::NoteCloseCancel))
            .unwrap(),
        "[unavailable]"
    );
}

#[test]
fn missing_language_falls_back_to_english() {
    let locale = LanguageTag::parse("ja").unwrap();
    let english = LanguageTag::parse("en").unwrap();
    let mut entries = critical_only_entries();
    entries.push(RawMessage::plain(MessageId::NoteSaveBusy, "x"));
    let en = Catalog::new(english.clone(), 1, &entries).unwrap();
    let ja_entries: Vec<RawMessage> = entries
        .iter()
        .copied()
        .filter(|entry| entry.id != MessageId::NoteSaveBusy)
        .collect();
    let ja = Catalog::new(locale.clone(), 1, &ja_entries).unwrap();
    let set = CatalogSet::from_catalogs(vec![en, ja]).unwrap();
    let resolved = set.resolve(&locale).unwrap();
    assert_eq!(
        resolved
            .render(&Message::new(MessageId::NoteSaveBusy))
            .unwrap(),
        "x"
    );
    assert!(resolved.diagnostics().iter().any(|d| matches!(
        d,
        Diagnostic::MissingMessage {
            id: MessageId::NoteSaveBusy,
            ..
        }
    )));
}

#[test]
fn missing_critical_close_titles_still_return_missing_critical() {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = critical_only_entries()
        .into_iter()
        .filter(|entry| {
            entry.id != MessageId::NoteCloseTabTitle && entry.id != MessageId::NoteCloseWindowTitle
        })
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
    let window_message = Message::with_texts(
        MessageId::NoteCloseWindowTitle,
        &[("display", "1"), ("title", "Untitled MD")],
    );
    assert_eq!(
        resolved.render(&window_message),
        Err(RenderError::MissingCritical(
            MessageId::NoteCloseWindowTitle
        ))
    );
    assert!(MessageId::Close.critical());
    assert!(!MessageId::NoteSaveAction.critical());
}
