use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageId, RawMessage, RenderError,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"note.home.markdown_notice|Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Saving an opened disk file updates that file after a safety check; use Save a copy to create a new file.|Markdown 源码：新建标签页、打开内存副本，或从磁盘打开 Markdown 文件。保存已打开的磁盘文件会在安全检查后更新该文件；使用“另存为副本”可创建新文件。|Markdown 原始碼：建立分頁、開啟記憶體副本，或從磁碟開啟 Markdown 檔案。儲存已開啟的磁碟檔案會在安全檢查後更新該檔案；使用「另存為副本」可建立新檔案。|Markdown ソース：タブを作成するか、メモリコピーを開くか、ディスクから Markdown ファイルを開きます。ディスクから開いたファイルを保存すると、安全チェック後にそのファイルが更新されます。新しいファイルを作成するには「コピーを保存」を使用します。|Markdown 소스: 탭을 만들거나, 메모리 사본을 열거나, 디스크에서 Markdown 파일을 엽니다. 디스크에서 연 파일을 저장하면 안전 검사 후 해당 파일이 업데이트됩니다. 새 파일을 만들려면 사본 저장을 사용하세요.|Código fuente de Markdown: crea una pestaña, abre una copia en memoria o abre un archivo de Markdown desde el disco. Guardar un archivo abierto desde el disco actualiza ese archivo tras una comprobación de seguridad; usa Guardar una copia para crear un archivo nuevo.
note.templates.notice|Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home.|本切片尚未连接模板（没有保险库或目录）。访问模板页时 Markdown 标签页会保持打开；请从首页新建或打开一个。|本切片尚未連接範本（沒有保險庫或目錄）。造訪範本頁面時 Markdown 分頁會保持開啟；請從首頁新建或開啟一個。|このスライスではテンプレートは接続されていません（保管庫やカタログはありません）。テンプレートページを表示している間も Markdown タブは開いたままで、ホームから作成または開いてください。|이 슬라이스에서는 템플릿이 연결되지 않았습니다(보관함 또는 카탈로그 없음). 템플릿 페이지를 방문하는 동안 Markdown 탭은 열린 상태로 유지되며, Home에서 새로 만들거나 여세요.|Las plantillas no están conectadas en este fragmento (no hay bóveda ni catálogo). Las pestañas de Markdown siguen abiertas mientras visitas la página de plantillas; crea o abre una desde Inicio.
note.open.memory_label|Open Markdown file (memory only)…|打开 Markdown 文件（仅内存）…|開啟 Markdown 檔案（僅記憶體）…|Markdown ファイルを開く（メモリのみ）…|Markdown 파일 열기(메모리 전용)…|Abrir archivo Markdown (solo en memoria)…
note.open.pending|Waiting for a file selection…|等待选择文件…|等待選取檔案…|ファイルの選択を待っています…|파일 선택을 기다리는 중…|Esperando la selección de un archivo…
note.open.cancelled|No file was selected; no tab was added.|未选择文件；未添加标签页。|未選取檔案；未新增分頁。|ファイルが選択されなかったため、タブは追加されませんでした。|파일을 선택하지 않아 탭을 추가하지 않았습니다.|No se seleccionó ningún archivo; no se añadió ninguna pestaña.
note.open.reading|Reading the selected file…|正在读取所选文件…|正在讀取所選檔案…|選択したファイルを読み取っています…|선택한 파일을 읽는 중…|Leyendo el archivo seleccionado…
note.new_failed|Could not open a new memory tab: the in-memory document sequence is exhausted.|无法打开新的内存标签页：内存文档序列已耗尽。|無法開啟新的記憶體分頁：記憶體文件序列已耗盡。|新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。|새 메모리 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.|No se pudo abrir una nueva pestaña en memoria: la secuencia de documentos en memoria está agotada.
note.open.copy_notice|Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.|仅以内存副本方式打开；原文件不会被修改。保存会写入新文件，绝不会覆盖原文件。|僅以記憶體副本方式開啟；原始檔案不會被修改。儲存會寫入新檔案，絕不會覆寫原始檔案。|メモリコピーとしてのみ開きました。元のファイルは変更されません。保存すると新しいファイルに書き込まれ、元のファイルを上書きすることはありません。|메모리 사본으로만 열었습니다. 원본 파일은 수정되지 않습니다. 저장하면 새 파일에 쓰며 원본을 덮어쓰지 않습니다.|Abierto solo como copia en memoria; el archivo original no se modifica. Guardar escribe un archivo nuevo y nunca sobrescribe el original.
note.open.disk_notice|Opened from the original file. Saving writes back to this file after a safety check; use Save a copy to create a new file.|已从原文件打开。保存会在安全检查后写回此文件；使用“另存为副本”可创建新文件。|已從原始檔案開啟。儲存會在安全檢查後寫回此檔案；使用「另存為副本」可建立新檔案。|元のファイルから開きました。保存すると安全チェック後にこのファイルへ書き戻されます。新しいファイルを作成するには「コピーを保存」を使用します。|원본 파일에서 열었습니다. 저장하면 안전 검사 후 이 파일에 다시 씁니다. 새 파일을 만들려면 사본 저장을 사용하세요.|Abierto desde el archivo original. Guardar vuelve a escribir en este archivo tras una comprobación de seguridad; usa Guardar una copia para crear un archivo nuevo.
note.editor.label|Markdown source|Markdown 源码|Markdown 原始碼|Markdown ソース|Markdown 소스|Código fuente de Markdown
note.editor.placeholder|Type Markdown source…|输入 Markdown 源码…|輸入 Markdown 原始碼…|Markdown ソースを入力…|Markdown 소스 입력…|Escribe código fuente de Markdown…
note.editor.source.memory|Memory source (not saved)|内存源码（未保存）|記憶體原始碼（未儲存）|メモリ内ソース（未保存）|메모리 소스(저장되지 않음)|Código fuente en memoria (sin guardar)
note.editor.source.document|Document source|文档源码|文件原始碼|文書ソース|문서 소스|Código fuente del documento
note.editor.edit_rejected|Edit rejected; the source was restored to the last accepted memory text.|编辑被拒绝；源码已恢复为上次接受的内存文本。|編輯遭拒；原始碼已還原為上次接受的記憶體文字。|編集が拒否されたため、ソースを最後に受け付けられたメモリ内テキストに戻しました。|편집이 거부되어 소스를 마지막으로 수락된 메모리 텍스트로 되돌렸습니다.|Edición rechazada; el código fuente se restauró al último texto en memoria aceptado.
note.editor.revision|Revision 12|修订 12|修訂 12|リビジョン 12|리비전 12|Revisión 12
note.untitled.md|Untitled MD|未命名 MD|未命名 MD|無題の MD|제목 없는 MD|MD sin título
note.untitled.mdx|Untitled MDX|未命名 MDX|未命名 MDX|無題の MDX|제목 없는 MDX|MDX sin título
note.input_pending|Finish (Enter) or cancel (Esc) the input method composition first.|请先完成（Enter）或取消（Esc）输入法组合。|請先完成（Enter）或取消（Esc）輸入法組合。|先に入力メソッドの変換を確定（Enter）またはキャンセル（Esc）してください。|먼저 입력기 조합을 완료(Enter)하거나 취소(Esc)하세요.|Primero termina (Enter) o cancela (Esc) la composición del método de entrada.
note.open.error.too_large|The selected file is larger than the 8 MiB memory-only limit; no tab was opened.|所选文件超过 8 MiB 的仅内存上限；未打开标签页。|所選檔案超過 8 MiB 的僅記憶體上限；未開啟分頁。|選択したファイルはメモリのみの上限 8 MiB を超えているため、タブを開きませんでした。|선택한 파일이 메모리 전용 8 MiB 한도를 초과하여 탭을 열지 않았습니다.|El archivo seleccionado supera el límite de 8 MiB solo en memoria; no se abrió ninguna pestaña.
note.open.error.not_markdown|The selected file is not a .md or .mdx file; no tab was opened.|所选文件不是 .md 或 .mdx 文件；未打开标签页。|所選檔案不是 .md 或 .mdx 檔案；未開啟分頁。|選択したファイルは .md または .mdx ファイルではないため、タブを開きませんでした。|선택한 파일이 .md 또는 .mdx 파일이 아니어서 탭을 열지 않았습니다.|El archivo seleccionado no es un archivo .md o .mdx; no se abrió ninguna pestaña.
note.open.error.invalid_text|The selected file is not valid UTF-8 text; no tab was opened.|所选文件不是有效的 UTF-8 文本；未打开标签页。|所選檔案不是有效的 UTF-8 文字；未開啟分頁。|選択したファイルは有効な UTF-8 テキストではないため、タブを開きませんでした。|선택한 파일이 유효한 UTF-8 텍스트가 아니어서 탭을 열지 않았습니다.|El archivo seleccionado no es texto UTF-8 válido; no se abrió ninguna pestaña.
note.open.error.unreadable|The selected file could not be read; no tab was opened.|无法读取所选文件；未打开标签页。|無法讀取所選檔案；未開啟分頁。|選択したファイルを読み取れなかったため、タブを開きませんでした。|선택한 파일을 읽을 수 없어 탭을 열지 않았습니다.|No se pudo leer el archivo seleccionado; no se abrió ninguna pestaña.
note.open.error.state_changed|The file was not opened because the window state changed; no tab was added.|窗口状态已改变，因此未打开文件；未添加标签页。|視窗狀態已改變，因此未開啟檔案；未新增分頁。|ウィンドウの状態が変わったためファイルを開かず、タブも追加しませんでした。|창 상태가 바뀌어 파일을 열지 않았고 탭도 추가하지 않았습니다.|No se abrió el archivo porque cambió el estado de la ventana; no se añadió ninguna pestaña.
note.open.error.ticket_exhausted|Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.|内存票据已耗尽，无法启动文件选择；未打开标签页。|記憶體票券已耗盡，無法啟動檔案選取；未開啟分頁。|メモリ内のチケットを使い切ったためファイル選択を開始できず、タブを開きませんでした。|메모리 티켓을 모두 사용하여 파일 선택을 시작할 수 없었고 탭을 열지 않았습니다.|No se pudo iniciar la selección de archivo porque el ticket en memoria está agotado; no se abrió ninguna pestaña.
note.open.error.sequence_exhausted|Could not open a new memory tab: the in-memory document sequence is exhausted.|无法打开新的内存标签页：内存文档序列已耗尽。|無法開啟新的記憶體分頁：記憶體文件序列已耗盡。|新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。|새 메모리 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.|No se pudo abrir una nueva pestaña en memoria: la secuencia de documentos en memoria está agotada.
note.disk_open.error.dialog_unavailable|The file dialog is unavailable; no tab was added.|文件对话框不可用；未添加标签页。|檔案對話方塊無法使用；未新增分頁。|ファイル ダイアログを使用できないため、タブは追加されませんでした。|파일 대화상자를 사용할 수 없어 탭을 추가하지 않았습니다.|El diálogo de archivos no está disponible; no se añadió ninguna pestaña.
note.disk_open.error.path_invalid|The selected path cannot be used as a Markdown file; no tab was opened.|所选路径不能用作 Markdown 文件；未打开标签页。|所選路徑無法作為 Markdown 檔案使用；未開啟分頁。|選択したパスは Markdown ファイルとして使用できないため、タブを開きませんでした。|선택한 경로를 Markdown 파일로 사용할 수 없어 탭을 열지 않았습니다.|La ruta seleccionada no se puede usar como archivo de Markdown; no se abrió ninguna pestaña.
note.disk_open.error.too_large|The selected file is larger than the 8 MiB open limit; no tab was opened.|所选文件超过 8 MiB 的打开上限；未打开标签页。|所選檔案超過 8 MiB 的開啟上限；未開啟分頁。|選択したファイルは 8 MiB の読み込み上限を超えているため、タブを開きませんでした。|선택한 파일이 8 MiB 열기 한도를 초과하여 탭을 열지 않았습니다.|El archivo seleccionado supera el límite de apertura de 8 MiB; no se abrió ninguna pestaña.
note.disk_open.error.missing|The selected file no longer exists; no tab was opened.|所选文件已不存在；未打开标签页。|所選檔案已不存在；未開啟分頁。|選択したファイルはもう存在しないため、タブを開きませんでした。|선택한 파일이 더 이상 존재하지 않아 탭을 열지 않았습니다.|El archivo seleccionado ya no existe; no se abrió ninguna pestaña.
note.disk_open.error.unsafe|The selected path is not a safe regular file; it was not opened and no tab was added.|所选路径不是安全的普通文件；未打开该路径，也未添加标签页。|所選路徑不是安全的一般檔案；未開啟該路徑，也未新增分頁。|選択したパスは安全な通常ファイルではないため、開かずタブも追加しませんでした。|선택한 경로가 안전한 일반 파일이 아니어서 열지 않았고 탭도 추가하지 않았습니다.|La ruta seleccionada no es un archivo normal seguro; no se abrió y no se añadió ninguna pestaña.
note.disk_open.error.unsafe_path|The selected path contains a symlink; it was not followed and no tab was opened.|所选路径包含符号链接；未跟随该链接，也未打开标签页。|所選路徑包含符號連結；未跟隨該連結，也未開啟分頁。|選択したパスにシンボリック リンクが含まれているため、たどらずタブも開きませんでした。|선택한 경로에 심볼릭 링크가 포함되어 있어 따르지 않았고 탭도 열지 않았습니다.|La ruta seleccionada contiene un enlace simbólico; no se siguió y no se abrió ninguna pestaña.
note.disk_open.error.parent_missing|The selected file's folder no longer exists; no tab was opened.|所选文件所在的文件夹已不存在；未打开标签页。|所選檔案所在的資料夾已不存在；未開啟分頁。|選択したファイルのフォルダーはもう存在しないため、タブを開きませんでした。|선택한 파일의 폴더가 더 이상 존재하지 않아 탭을 열지 않았습니다.|La carpeta del archivo seleccionado ya no existe; no se abrió ninguna pestaña.
note.disk_open.error.parent_not_directory|The selected file's parent is not a directory; no tab was opened.|所选文件的父级不是目录；未打开标签页。|所選檔案的父層不是目錄；未開啟分頁。|選択したファイルの親がディレクトリではないため、タブを開きませんでした。|선택한 파일의 상위 항목이 디렉터리가 아니어서 탭을 열지 않았습니다.|El elemento padre del archivo seleccionado no es un directorio; no se abrió ninguna pestaña.
note.disk_open.error.permission|The selected file could not be read: permission denied; no tab was opened.|无法读取所选文件：权限被拒绝；未打开标签页。|無法讀取所選檔案：權限遭拒；未開啟分頁。|選択したファイルを読み取れませんでした（アクセス許可が拒否されました）。タブは開きませんでした。|선택한 파일을 읽을 수 없었습니다(권한 거부). 탭을 열지 않았습니다.|No se pudo leer el archivo seleccionado: permiso denegado; no se abrió ninguna pestaña.
note.disk_open.error.unsupported|This system cannot safely open the selected file; no fallback was attempted and no tab was opened.|此系统无法安全打开所选文件；未尝试回退，也未打开标签页。|此系統無法安全開啟所選檔案；未嘗試退回方案，也未開啟分頁。|このシステムでは選択したファイルを安全に開けないため、フォールバックは試さず、タブも開きませんでした。|이 시스템에서 선택한 파일을 안전하게 열 수 없어 대체 방법을 시도하지 않았고 탭도 열지 않았습니다.|Este sistema no puede abrir de forma segura el archivo seleccionado; no se intentó ninguna alternativa y no se abrió ninguna pestaña.
note.disk_open.error.changed|The selected file changed while it was being read; no tab was opened. Reopen it to try again.|读取期间所选文件已更改；未打开标签页。请重新打开以重试。|讀取期間所選檔案已變更；未開啟分頁。請重新開啟以重試。|読み取り中に選択したファイルが変更されたため、タブを開きませんでした。もう一度開いて再試行してください。|읽는 동안 선택한 파일이 변경되어 탭을 열지 않았습니다. 다시 열어 재시도하세요.|El archivo seleccionado cambió mientras se leía; no se abrió ninguna pestaña. Vuelve a abrirlo para intentarlo de nuevo.
note.disk_open.error.sequence_exhausted|Could not open a new file tab: the in-memory document sequence is exhausted.|无法打开新的文件标签页：内存文档序列已耗尽。|無法開啟新的檔案分頁：記憶體文件序列已耗盡。|新しいファイルタブを開けませんでした。メモリ内の文書通し番号を使い切りました。|새 파일 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.|No se pudo abrir una nueva pestaña de archivo: la secuencia de documentos en memoria está agotada.
note.disk_open.error.busy|Another file operation is still finishing; no tab was opened.|另一个文件操作仍在完成中；未打开标签页。|另一個檔案操作仍在完成中；未開啟分頁。|別のファイル操作がまだ完了していないため、タブを開きませんでした。|다른 파일 작업이 아직 끝나지 않아 탭을 열지 않았습니다.|Otra operación de archivo aún se está terminando; no se abrió ninguna pestaña.
note.disk_open.error.format_conflict|The selected file is already open as a different Markdown format; no tab was added.|所选文件已以另一种 Markdown 格式打开；未添加标签页。|所選檔案已以另一種 Markdown 格式開啟；未新增分頁。|選択したファイルは別の Markdown 形式ですでに開かれているため、タブは追加されませんでした。|선택한 파일이 다른 Markdown 형식으로 이미 열려 있어 탭을 추가하지 않았습니다.|El archivo seleccionado ya está abierto con otro formato de Markdown; no se añadió ninguna pestaña.
note.disk_open.error.worker_panic|The file open worker stopped unexpectedly; no tab was added.|文件打开工作线程意外停止；未添加标签页。|檔案開啟工作執行緒意外停止；未新增分頁。|ファイルを開くワーカーが予期せず停止したため、タブは追加されませんでした。|파일 열기 작업자가 예기치 않게 중지되어 탭을 추가하지 않았습니다.|El proceso de apertura de archivos se detuvo inesperadamente; no se añadió ninguna pestaña."#;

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

fn row_message(key: &str) -> Message {
    if key == "note.editor.revision" {
        Message::with_text(id_for_key(key), "revision", "12")
    } else {
        Message::new(id_for_key(key))
    }
}

#[test]
fn note_home_copy_is_exact_in_six_locales() {
    let mut rows = 0;
    for row in TABLE.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
        assert!(!id.critical(), "{:?} must be non-critical", id);
        let expected_args: &[&str] = if cells[0] == "note.editor.revision" {
            &["revision"]
        } else {
            &[]
        };
        assert_eq!(id.argument_names(), expected_args, "{}", cells[0]);
        assert!(!id.plural(), "{}", cells[0]);
        let message = row_message(cells[0]);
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
    assert_eq!(rows, 40);
}

#[test]
fn error_mapping_count_is_23_distinct_ids() {
    let error_keys = [
        "note.open.error.too_large",
        "note.open.error.not_markdown",
        "note.open.error.invalid_text",
        "note.open.error.unreadable",
        "note.open.error.state_changed",
        "note.open.error.ticket_exhausted",
        "note.open.error.sequence_exhausted",
        "note.input_pending",
        "note.disk_open.error.dialog_unavailable",
        "note.disk_open.error.path_invalid",
        "note.disk_open.error.too_large",
        "note.disk_open.error.missing",
        "note.disk_open.error.unsafe",
        "note.disk_open.error.unsafe_path",
        "note.disk_open.error.parent_missing",
        "note.disk_open.error.parent_not_directory",
        "note.disk_open.error.permission",
        "note.disk_open.error.unsupported",
        "note.disk_open.error.changed",
        "note.disk_open.error.sequence_exhausted",
        "note.disk_open.error.busy",
        "note.disk_open.error.format_conflict",
        "note.disk_open.error.worker_panic",
    ];
    let ids: std::collections::BTreeSet<MessageId> =
        error_keys.iter().map(|key| id_for_key(key)).collect();
    assert_eq!(ids.len(), 23);
}

#[test]
fn revision_arguments_are_single_pass_text() {
    let id = MessageId::NoteRevision;
    assert_eq!(id.argument_names(), &["revision"]);
    assert!(!id.plural());
    assert!(!id.critical());
    let message = Message::with_text(id, "revision", "x {revision} \u{202e}");
    assert_eq!(
        resolved("en").render(&message).unwrap(),
        "Revision x {revision} \u{202e}"
    );
    assert!(matches!(
        resolved("en").render(&Message::new(id)),
        Err(RenderError::Arguments(MessageId::NoteRevision))
    ));
    assert!(matches!(
        resolved("en").render(&Message::with_text(id, "wrong", "1")),
        Err(RenderError::Arguments(MessageId::NoteRevision))
    ));
    assert!(matches!(
        resolved("en").render(&Message::with_texts(id, &[("revision", "1"), ("x", "2")])),
        Err(RenderError::Arguments(MessageId::NoteRevision))
    ));
    assert!(matches!(
        resolved("en").render(&Message::count(id, 1)),
        Err(RenderError::Arguments(MessageId::NoteRevision))
    ));
    assert!(matches!(
        resolved("en").render(&Message::with_text(MessageId::NoteUntitledMd, "x", "1")),
        Err(RenderError::Arguments(MessageId::NoteUntitledMd))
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
    let rows: Vec<&str> = TABLE.lines().collect();
    assert_eq!(rows.len(), 40);
    for row in rows {
        let key = row.split('|').next().unwrap();
        let id = id_for_key(key);
        assert!(
            resolved.diagnostics().iter().any(|d| matches!(
                d,
                Diagnostic::MissingMessage { id: missing, .. } if *missing == id
            )),
            "missing diagnostic for {key}"
        );
        assert_eq!(
            resolved.render(&row_message(key)).unwrap(),
            "[unavailable]",
            "{key}"
        );
    }
    assert_eq!(
        resolved
            .render(&Message::with_texts(
                MessageId::NoteCloseTabTitle,
                &[("display", "1"), ("title", "draft")],
            ))
            .unwrap(),
        "1 draft"
    );
}

#[test]
fn missing_language_falls_back_to_english() {
    let locale = LanguageTag::parse("ja").unwrap();
    let english = LanguageTag::parse("en").unwrap();
    let mut entries = critical_only_entries();
    let untitled = RawMessage::plain(MessageId::NoteUntitledMd, "Untitled MD");
    entries.push(untitled);
    let en = Catalog::new(english.clone(), 1, &entries).unwrap();
    let ja_entries: Vec<RawMessage> = entries
        .iter()
        .copied()
        .filter(|entry| entry.id != MessageId::NoteUntitledMd)
        .collect();
    let ja = Catalog::new(locale.clone(), 1, &ja_entries).unwrap();
    let set = CatalogSet::from_catalogs(vec![en, ja]).unwrap();
    let resolved = set.resolve(&locale).unwrap();
    assert_eq!(
        resolved
            .render(&Message::new(MessageId::NoteUntitledMd))
            .unwrap(),
        "Untitled MD"
    );
    assert!(resolved.diagnostics().iter().any(|d| matches!(
        d,
        Diagnostic::MissingMessage {
            id: MessageId::NoteUntitledMd,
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
}
