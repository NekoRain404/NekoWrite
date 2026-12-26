use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = "\
home.open_writer|Open DOCX/ODT…|打开 DOCX/ODT…|開啟 DOCX/ODT…|DOCX/ODT を開く…|DOCX/ODT 열기…|Abrir DOCX/ODT…\n\
writer.open.pending|Waiting for a DOCX or ODT file…|等待选择 DOCX 或 ODT 文件…|等待選擇 DOCX 或 ODT 檔案…|DOCX または ODT ファイルの選択を待っています…|DOCX 또는 ODT 파일 선택을 기다리는 중…|Esperando un archivo DOCX u ODT…\n\
writer.open.reading|Reading DOCX/ODT preview…|正在读取 DOCX/ODT 预览…|正在讀取 DOCX/ODT 預覽…|DOCX/ODT プレビューを読み込んでいます…|DOCX/ODT 미리보기를 읽는 중…|Leyendo la vista previa de DOCX/ODT…\n\
writer.open.cancelled|Open cancelled; no tab was created.|已取消打开；未创建标签页。|已取消開啟；未建立分頁。|開くのをキャンセルしました。タブは作成されていません。|열기가 취소되었습니다. 탭이 생성되지 않았습니다.|Apertura cancelada; no se creó ninguna pestaña.\n\
writer.open.unsupported|Only .docx and .odt files can be opened in this preview.|此预览只能打开 .docx 和 .odt 文件。|此預覽只能開啟 .docx 和 .odt 檔案。|このプレビューで開けるのは .docx と .odt ファイルのみです。|이 미리보기에서는 .docx 및 .odt 파일만 열 수 있습니다.|Esta vista previa solo puede abrir archivos .docx y .odt.\n\
writer.open.too_large|The selected document exceeds the preview size or archive limits; no tab was created.|所选文档超过预览大小或归档上限；未创建标签页。|所選文件超過預覽大小或封存上限；未建立分頁。|選択した文書がプレビューサイズまたはアーカイブ上限を超えています。タブは作成されていません。|선택한 문서가 미리보기 크기 또는 보관 한도를 초과합니다. 탭이 생성되지 않았습니다.|El documento seleccionado supera los límites de tamaño o archivo de la vista previa; no se creó ninguna pestaña.\n\
writer.open.invalid|The selected file is not a valid DOCX or ODT document; no tab was created.|所选文件不是有效的 DOCX 或 ODT 文档；未创建标签页。|所選檔案不是有效的 DOCX 或 ODT 文件；未建立分頁。|選択したファイルは有効な DOCX または ODT 文書ではありません。タブは作成されていません。|선택한 파일이 유효한 DOCX 또는 ODT 문서가 아닙니다. 탭이 생성되지 않았습니다.|El archivo seleccionado no es un documento DOCX u ODT válido; no se creó ninguna pestaña.\n\
writer.open.password_protected|Password-protected documents are not supported in this preview; no tab was created.|此预览不支持受密码保护的文档；未创建标签页。|此預覽不支援受密碼保護的文件；未建立分頁。|このプレビューはパスワード保護された文書に対応していません。タブは作成されていません。|이 미리보기는 암호로 보호된 문서를 지원하지 않습니다. 탭이 생성되지 않았습니다.|Esta vista previa no admite documentos protegidos con contraseña; no se creó ninguna pestaña.\n\
writer.open.state_changed|The document could not be opened because the window changed; no tab was created.|窗口已变化，无法打开文档；未创建标签页。|視窗已變更，無法開啟文件；未建立分頁。|ウィンドウが変わったため文書を開けません。タブは作成されていません。|창이 변경되어 문서를 열 수 없습니다. 탭이 생성되지 않았습니다.|No se pudo abrir el documento porque la ventana cambió; no se creó ninguna pestaña.\n\
writer.open.exhausted|The document could not be opened because the open request sequence is exhausted; no tab was created.|打开请求序列已耗尽，无法打开文档；未创建标签页。|開啟請求序列已耗盡，無法開啟文件；未建立分頁。|開く要求のシーケンスを使い切りました。タブは作成されていません。|열기 요청 시퀀스가 소진되어 문서를 열 수 없습니다. 탭이 생성되지 않았습니다.|Se agotó la secuencia de solicitudes de apertura; no se creó ninguna pestaña.\n\
writer.open.failed|The document preview could not be prepared; no tab was created.|无法准备文档预览；未创建标签页。|無法準備文件預覽；未建立分頁。|文書プレビューを準備できません。タブは作成されていません。|문서 미리보기를 준비할 수 없습니다. 탭이 생성되지 않았습니다.|No se pudo preparar la vista previa del documento; no se creó ninguna pestaña.\n\
writer.open.limit_reached|The Writer preview limit has been reached; close a preview tab first.|已达到 Writer 预览上限；请先关闭一个预览标签页。|已達到 Writer 預覽上限；請先關閉一個預覽分頁。|Writer プレビューの上限に達しました。先にプレビュータブを閉じてください。|Writer 미리보기 한도에 도달했습니다. 먼저 미리보기 탭을 닫으세요.|Se alcanzó el límite de vistas previas de Writer; cierre primero una pestaña de vista previa.\n\
writer.preview.badge|Read-only text preview|只读纯文本预览|唯讀純文字預覽|読み取り専用のテキストプレビュー|읽기 전용 텍스트 미리보기|Vista previa de texto de solo lectura\n\
writer.preview.notice|Read-only plain-text preview. Formatting, tables, images, headers, footers, formulas, uncached fields, tracked deletions, and hidden text are not shown.|只读纯文本预览。不显示格式、表格、图片、页眉页脚、公式、无缓存字段、修订删除内容及隐藏文字。|唯讀純文字預覽。不顯示格式、表格、圖片、頁首頁尾、公式、無快取欄位、修訂刪除內容及隱藏文字。|読み取り専用のプレーンテキストプレビューです。書式、表、画像、ヘッダー/フッター、数式、キャッシュのないフィールド、変更履歴の削除、隠し文字は表示されません。|읽기 전용 일반 텍스트 미리보기입니다. 서식, 표, 이미지, 머리글/바닥글, 수식, 캐시 없는 필드, 변경 내용 추적의 삭제, 숨겨진 텍스트는 표시되지 않습니다.|Vista previa de texto sin formato de solo lectura. No se muestran formato, tablas, imágenes, encabezados/pies, fórmulas, campos sin caché, eliminaciones registradas ni texto oculto.\n\
writer.preview.truncated|Preview truncated to the first 262,144 characters; Save a copy still writes the complete original file.|预览已截断为前 262,144 个字符；另存副本仍会写出完整原文件。|預覽已截斷為前 262,144 個字元；另存副本仍會寫出完整原檔案。|プレビューは先頭 262,144 文字で切り詰められています。コピー保存は元ファイル全体を書き出します。|미리보기가 처음 262,144자로 잘렸습니다. 복사본 저장은 원본 파일 전체를 기록합니다.|La vista previa se truncó a los primeros 262.144 caracteres; Guardar una copia sigue escribiendo el archivo original completo.\n\
writer.copy.action|Save a copy…|另存副本…|另存副本…|コピーを保存…|복사본 저장…|Guardar una copia…\n\
writer.copy.pending|Waiting for a save location…|等待选择保存位置…|等待選擇儲存位置…|保存先の選択を待っています…|저장 위치를 기다리는 중…|Esperando una ubicación de guardado…\n\
writer.copy.running|Saving a copy…|正在保存副本…|正在儲存副本…|コピーを保存しています…|복사본을 저장하는 중…|Guardando una copia…\n\
writer.copy.saved|Copied the original file to the selected path.|已将原文件复制到所选路径。|已將原檔案複製到所選路徑。|元ファイルを選択したパスにコピーしました。|원본 파일을 선택한 경로에 복사했습니다.|Se copió el archivo original en la ruta seleccionada.\n\
writer.copy.cancelled|Save a copy cancelled; no file was written.|已取消另存副本；未写入文件。|已取消另存副本；未寫入檔案。|コピー保存をキャンセルしました。ファイルは書き込まれていません。|복사본 저장이 취소되었습니다. 파일이 기록되지 않았습니다.|Se canceló Guardar una copia; no se escribió ningún archivo.\n\
writer.copy.exists|The selected file already exists; nothing was overwritten.|所选文件已存在；未覆盖任何内容。|所選檔案已存在；未覆寫任何內容。|選択したファイルは既に存在します。何も上書きしていません。|선택한 파일이 이미 있습니다. 아무것도 덮어쓰지 않았습니다.|El archivo seleccionado ya existe; no se sobrescribió nada.\n\
writer.copy.not_created|The copy could not be created; no file was written.|无法创建副本；未写入任何文件。|無法建立副本；未寫入任何檔案。|コピーを作成できませんでした。ファイルは書き込まれていません。|복사본을 만들 수 없습니다. 파일이 기록되지 않았습니다.|No se pudo crear la copia; no se escribió ningún archivo.\n\
writer.copy.wrong_type|The selected file name must keep the original .docx or .odt extension; no file was written.|所选文件名必须保留原文件的 .docx 或 .odt 扩展名；未写入任何文件。|所選檔案名稱必須保留原檔案的 .docx 或 .odt 副檔名；未寫入任何檔案。|選択したファイル名は元ファイルの .docx または .odt 拡張子を維持する必要があります。ファイルは書き込まれていません。|선택한 파일 이름은 원본의 .docx 또는 .odt 확장자를 유지해야 합니다. 파일이 기록되지 않았습니다.|El archivo seleccionado debe conservar la extensión .docx o .odt original; no se escribió ningún archivo.\n\
writer.copy.unknown|The copy result could not be confirmed; the selected file may or may not exist. Check it before retrying.|无法确认副本结果；所选文件可能存在，也可能不存在。重试前请检查。|無法確認副本結果；所選檔案可能存在，也可能不存在。重試前請先檢查。|コピーの結果を確認できませんでした。選択したファイルが存在する場合としない場合があります。再試行する前に確認してください。|복사본 결과를 확인할 수 없습니다. 선택한 파일이 존재할 수도 있고 없을 수도 있습니다. 다시 시도하기 전에 확인하세요.|No se pudo confirmar el resultado de la copia; el archivo seleccionado puede existir o no. Compruébelo antes de reintentar.\n\
writer.copy.not_started|The copy could not be started; no file was written.|无法开始另存副本；未写入任何文件。|無法開始另存副本；未寫入任何檔案。|コピー保存を開始できませんでした。ファイルは書き込まれていません。|복사본 저장을 시작할 수 없습니다. 파일이 기록되지 않았습니다.|No se pudo iniciar Guardar una copia; no se escribió ningún archivo.\n\
writer.copy.stale|The copy result could not be applied because the tab changed; the file may or may not have been created. Check it before retrying.|标签页已变化，无法应用副本结果；文件可能已创建，也可能没有。重试前请检查。|分頁已變更，無法套用副本結果；檔案可能已建立，也可能沒有。重試前請檢查。|タブが変わったためコピーの結果を適用できません。ファイルが作成された可能性があります。再試行する前に確認してください。|탭이 변경되어 복사본 결과를 적용할 수 없습니다. 파일이 생성되었을 수 있습니다. 다시 시도하기 전에 확인하세요.|No se pudo aplicar el resultado de la copia porque la pestaña cambió; el archivo puede haberse creado o no. Compruébelo antes de reintentar.\n\
writer.copy.blocked|Save a copy is unavailable while another operation is in progress.|另一项操作正在进行时无法另存副本。|另一項操作進行中時無法另存副本。|別の操作が進行中のためコピーを保存できません。|다른 작업이 진행 중이어서 복사본을 저장할 수 없습니다.|Guardar una copia no está disponible mientras hay otra operación en curso.";

const SLICE: &str = include_str!("../src/message_id_slices/60_writer.ids");
const BASELINE: &str = include_str!("fixtures/slice_baselines/60_writer.ids.txt");

#[test]
fn writer_ids_slice_and_baseline_match_in_order() {
    assert_eq!(SLICE, BASELINE);
    let table_ids: Vec<&str> = TABLE
        .lines()
        .map(|row| row.split('|').next().expect("key"))
        .collect();
    assert_eq!(table_ids.len(), 27);
    let lines: Vec<&str> = SLICE.lines().collect();
    assert_eq!(lines.len(), 27);
    for (line, key) in lines.iter().zip(table_ids.iter()) {
        let id = MessageId::ALL
            .iter()
            .copied()
            .find(|id| id.key() == *key)
            .unwrap_or_else(|| panic!("missing key {key}"));
        assert_eq!(format!("{id:?}"), *line);
    }
}

#[test]
fn writer_copy_is_exact_in_six_locales_and_noncritical() {
    let catalogs = builtin_catalogs().expect("builtin catalogs");
    let expected_count = TABLE.lines().count();
    assert_eq!(expected_count, 27);
    let mut count = 0;
    for row in TABLE.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = MessageId::ALL
            .iter()
            .copied()
            .find(|id| id.key() == cells[0])
            .unwrap_or_else(|| panic!("missing key {}", cells[0]));
        assert!(!id.critical(), "{id:?}");
        assert!(id.argument_names().is_empty(), "{id:?}");
        for (locale, copy) in LOCALES.iter().zip(&cells[1..]) {
            let resolved = catalogs
                .resolve(&LanguageTag::parse(locale).expect("locale"))
                .expect("resolve");
            assert_eq!(
                resolved.render(&Message::new(id)).expect("render"),
                *copy,
                "{} in {locale}",
                cells[0]
            );
        }
        count += 1;
    }
    assert_eq!(count, 27);
}
