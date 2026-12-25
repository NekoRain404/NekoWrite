use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

const EXACT_COPY: &str = r#"migration_intent.action.record|Record migration intent…|记录迁移意图…|記錄遷移意圖…|移行意図を記録…|마이그레이션 의도 기록…|Registrar intención de migración…
migration_intent.confirm.title|Record migration intent|记录迁移意图|記錄遷移意圖|移行意図を記録|마이그레이션 의도 기록|Registrar intención de migración
migration_intent.confirm.note|This creates only a pending migration intent marker. No data is copied and no folder is verified, selected, or migrated.|此操作仅创建待处理迁移意图标记。不会复制任何数据，也不会验证、选择或迁移任何文件夹。|此操作僅建立待處理遷移意圖標記。不會複製任何資料，也不會驗證、選取或遷移任何資料夾。|保留中の移行意図マーカーのみを作成します。データはコピーされず、フォルダーも検証、選択、移行されません。|대기 중인 마이그레이션 의도 마커만 생성합니다. 데이터는 복사되지 않으며 폴더도 검증, 선택 또는 마이그레이션되지 않습니다.|Esto solo crea un marcador de intención de migración pendiente. No se copian datos y no se verifica, selecciona ni migra ninguna carpeta.
migration_intent.confirm.target_label|Proposed location (absent)|拟议位置（不存在）|擬議位置（不存在）|提案された場所（存在しない）|제안된 위치(없음)|Ubicación propuesta (ausente)
migration_intent.confirm.marker_label|Pending migration intent marker (absent; to be created)|待处理迁移意图标记（不存在；将创建）|待處理遷移意圖標記（不存在；將建立）|保留中の移行意図マーカー（存在しない。作成予定）|대기 중인 마이그레이션 의도 마커(없음, 생성 예정)|Marcador de intención de migración pendiente (ausente; se creará)
migration_intent.confirm.impact|Only the pending migration intent marker will be created. No migration data is copied; no folder is verified, selected, or changed; no settings, documents, or services are opened.|只会创建待处理迁移意图标记。不会复制任何迁移数据；不会验证、选择或更改任何文件夹；不会打开任何设置、文档或服务。|只會建立待處理遷移意圖標記。不會複製任何遷移資料；不會驗證、選取或變更任何資料夾；不會開啟任何設定、文件或服務。|保留中の移行意図マーカーのみを作成します。移行データはコピーされず、フォルダーも検証、選択、変更されず、設定、文書、サービスも開かれません。|대기 중인 마이그레이션 의도 마커만 생성됩니다. 마이그레이션 데이터는 복사되지 않고 폴더도 검증, 선택 또는 변경되지 않으며 설정, 문서 또는 서비스도 열리지 않습니다.|Solo se creará el marcador de intención de migración pendiente. No se copian datos de migración; no se verifica, selecciona ni cambia ninguna carpeta; no se abren configuración, documentos ni servicios.
migration_intent.action.record_intent|Record intent|记录意图|記錄意圖|意図を記録|의도 기록|Registrar intención
migration_intent.running.title|Recording migration intent|正在记录迁移意图|正在記錄遷移意圖|移行意図を記録中|마이그레이션 의도 기록 중|Registrando intención de migración
migration_intent.running.message|Creating the pending migration intent marker…|正在创建待处理迁移意图标记…|正在建立待處理遷移意圖標記…|保留中の移行意図マーカーを作成しています…|대기 중인 마이그레이션 의도 마커를 생성하는 중…|Creando el marcador de intención de migración pendiente…
migration_intent.running.cancel_requested|Cancellation requested; waiting for the intent operation to stop…|已请求取消；正在等待意图操作停止…|已要求取消；正在等待意圖操作停止…|キャンセルが要求されました。意図操作の停止を待っています…|취소가 요청되었습니다. 의도 작업이 중지되기를 기다리는 중…|Se solicitó la cancelación; esperando a que se detenga la operación de intención…
migration_intent.outcome.recorded|Migration intent recorded|迁移意图已记录|遷移意圖已記錄|移行意図を記録しました|마이그레이션 의도 기록됨|Intención de migración registrada
migration_intent.outcome.already_recorded|Migration intent already recorded|迁移意图已存在记录|遷移意圖已有記錄|移行意図は既に記録されています|마이그레이션 의도가 이미 기록됨|La intención de migración ya está registrada
migration_intent.outcome.not_confirmed|Migration intent not confirmed|迁移意图未确认|遷移意圖未確認|移行意図を確認できません|마이그레이션 의도 확인되지 않음|Intención de migración sin confirmar
migration_intent.outcome.not_recorded|Migration intent not recorded|迁移意图未记录|遷移意圖未記錄|移行意図は記録されていません|마이그레이션 의도 기록되지 않음|Intención de migración no registrada
legacy_preview.title|Legacy folder preview (read-only)|旧文件夹预览（只读）|舊資料夾預覽（唯讀）|旧フォルダーのプレビュー（読み取り専用）|레거시 폴더 미리 보기(읽기 전용)|Vista previa de la carpeta heredada (solo lectura)
legacy_preview.note|Read-only list of top-level entries in the legacy folder. File contents are not read.|只读列出旧文件夹中的顶层条目。不会读取文件内容。|唯讀列出舊資料夾中的頂層項目。不會讀取檔案內容。|旧フォルダー内の最上位エントリを読み取り専用で一覧表示します。ファイルの内容は読み取りません。|레거시 폴더의 최상위 항목을 읽기 전용으로 나열합니다. 파일 내용은 읽지 않습니다.|Lista de solo lectura de las entradas de nivel superior de la carpeta heredada. No se leen los contenidos de los archivos.
legacy_preview.boundary|No entries or file contents are copied, created, modified, or migrated; filesystem access-time metadata may still be updated.|不会复制、创建、修改或迁移任何条目或文件内容；文件系统访问时间元数据仍可能更新。|不會複製、建立、修改或遷移任何項目或檔案內容；檔案系統存取時間中繼資料仍可能更新。|エントリやファイル内容はコピー、作成、変更、移行されません。ファイルシステムのアクセス時刻メタデータは更新される場合があります。|항목이나 파일 내용은 복사, 생성, 수정 또는 마이그레이션되지 않습니다. 파일 시스템 접근 시간 메타데이터는 업데이트될 수 있습니다.|No se copian, crean, modifican ni migran entradas ni contenidos de archivos; los metadatos de hora de acceso del sistema de archivos aún pueden actualizarse.
legacy_preview.running.message|Listing top-level entries (read-only). File contents are not read.|正在列出顶层条目（只读）。不会读取文件内容。|正在列出頂層項目（唯讀）。不會讀取檔案內容。|最上位エントリを一覧表示中（読み取り専用）。ファイルの内容は読み取りません。|최상위 항목을 나열하는 중(읽기 전용). 파일 내용은 읽지 않습니다.|Listando entradas de nivel superior (solo lectura). No se leen los contenidos de los archivos.
legacy_preview.empty|No top-level entries were found.|未找到顶层条目。|找不到頂層項目。|最上位エントリが見つかりませんでした。|최상위 항목을 찾지 못했습니다.|No se encontraron entradas de nivel superior.
legacy_preview.truncated|Truncated: only a bounded prefix of top-level entries is shown. More entries may exist.|已截断：仅显示有限数量的顶层条目前缀。可能存在更多条目。|已截斷：僅顯示有限的頂層項目前綴。可能有更多項目。|切り詰められました。最上位エントリの限られた先頭部分のみ表示しています。さらにエントリが存在する可能性があります。|잘림: 최상위 항목의 제한된 접두사만 표시됩니다. 항목이 더 있을 수 있습니다.|Truncado: solo se muestra un prefijo acotado de las entradas de nivel superior. Pueden existir más entradas.
legacy_preview.symlink_note|Symlink entries are listed without following them.|符号链接条目会列出，但不会跟随。|符號連結項目會列出，但不會跟隨。|シンボリックリンクのエントリは、追跡せずに一覧表示されます。|심볼릭 링크 항목은 따라가지 않고 나열됩니다.|Las entradas de enlace simbólico se listan sin seguirlas.
legacy_preview.special_note|Special entries are listed from metadata only; they are not opened or read.|特殊条目仅根据元数据列出；不会打开或读取。|特殊項目僅依中繼資料列出；不會開啟或讀取。|特殊エントリはメタデータのみから一覧表示され、開いたり読み取ったりしません。|특수 항목은 메타데이터만으로 나열되며 열거나 읽지 않습니다.|Las entradas especiales se listan solo desde metadatos; no se abren ni se leen.
legacy_preview.size_overflow|Listed regular-file size total is too large to display safely.|列出的普通文件大小总计过大，无法安全显示。|列出的一般檔案大小總計過大，無法安全顯示。|一覧表示された通常ファイルの合計サイズが大きすぎて安全に表示できません。|나열된 일반 파일 크기 합계가 너무 커서 안전하게 표시할 수 없습니다.|El total de tamaños de archivos regulares listados es demasiado grande para mostrarlo de forma segura.
reconciliation.title|Pending migration intent (read-only)|待处理迁移意图（只读）|待處理遷移意圖（唯讀）|保留中の移行意図（読み取り専用）|대기 중인 마이그레이션 의도(읽기 전용)|Intención de migración pendiente (solo lectura)
reconciliation.note|Read-only review of the pending migration intent marker. Nothing is migrated, verified, overwritten, or deleted.|对待处理的迁移意图标记进行只读查看。不会迁移、验证、覆盖或删除任何内容。|對待處理遷移意圖標記進行唯讀檢視。不會遷移、驗證、覆寫或刪除任何內容。|保留中の移行意図マーカーを読み取り専用で確認します。移行、検証、上書き、削除は一切行いません。|대기 중인 마이그레이션 의도 마커를 읽기 전용으로 검토합니다. 아무것도 마이그레이션, 검증, 덮어쓰기 또는 삭제되지 않습니다.|Revisión de solo lectura del marcador de intención de migración pendiente. No se migra, verifica, sobrescribe ni elimina nada.
reconciliation.current_source_label|Current legacy location (unverified)|当前旧位置（未验证）|目前舊位置（未驗證）|現在の旧保存場所（未検証）|현재 레거시 위치(미검증)|Ubicación heredada actual (sin verificar)
reconciliation.current_target_label|Current proposed location|当前拟议位置|目前擬議位置|現在の提案された保存場所|현재 제안된 위치|Ubicación propuesta actual
reconciliation.marker_label|Pending migration intent marker|待处理迁移意图标记|待處理遷移意圖標記|保留中の移行意図マーカー|대기 중인 마이그레이션 의도 마커|Marcador de intención de migración pendiente
reconciliation.running.message|Reading the pending migration intent marker (read-only)…|正在读取待处理迁移意图标记（只读）…|正在讀取待處理遷移意圖標記（唯讀）…|保留中の移行意図マーカーを読み取り専用で読み取っています…|대기 중인 마이그레이션 의도 마커를 읽기 전용으로 읽는 중…|Leyendo el marcador de intención de migración pendiente (solo lectura)…
reconciliation.record_source_label|Recorded legacy source|已记录的旧来源|已記錄的舊來源|記録済みの旧ソース|기록된 레거시 원본|Origen heredado registrado
reconciliation.record_target_label|Recorded proposed target|已记录的拟议目标|已記錄的擬議目標|記録済みの提案ターゲット|기록된 제안 대상|Destino propuesto registrado
reconciliation.record_format|Record format: {format}|记录格式：{format}|記錄格式：{format}|記録形式：{format}|기록 형식: {format}|Formato del registro: {format}
reconciliation.record_confirmation|Confirmation version: {version}|确认版本：{version}|確認版本：{version}|確認バージョン：{version}|확인 버전: {version}|Versión de confirmación: {version}
reconciliation.action.copy_report|Copy review report|复制查看报告|複製檢視報告|レビューレポートをコピー|검토 보고서 복사|Copiar informe de revisión
startup.label.legacy_folder_unverified|Legacy folder (unverified)|旧文件夹（未验证）|舊資料夾（未驗證）|旧フォルダー（未検証）|레거시 폴더(미검증)|Carpeta heredada (sin verificar)
startup.running_note.write|Closing returns to Home; the write already in progress is not interrupted and its late result is discarded.|关闭将返回首页；已开始的写入不会中断，迟到结果会被丢弃。|關閉將返回首頁；已開始的寫入不會中斷，延遲的結果會被捨棄。|閉じるとホームに戻ります。進行中の書き込みは中断されず、遅れて届いた結果は破棄されます。|닫으면 Home으로 돌아갑니다. 이미 진행 중인 쓰기는 중단되지 않으며 늦게 도착한 결과는 버려집니다.|Cerrar vuelve a Inicio; la escritura en curso no se interrumpe y su resultado tardío se descarta.
startup.running_note.read|Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.|关闭将返回首页；已开始的读取不会中断，迟到结果会被丢弃。|關閉將返回首頁；已開始的讀取不會中斷，延遲的結果會被捨棄。|閉じるとホームに戻ります。進行中の読み取りは中断されず、遅れて届いた結果は破棄されます。|닫으면 Home으로 돌아갑니다. 이미 진행 중인 읽기는 중단되지 않으며 늦게 도착한 결과는 버려집니다.|Cerrar vuelve a Inicio; la lectura en curso no se interrumpe y su resultado tardío se descarta."#;

const IDS: [(&str, MessageId, &[&str]); 37] = [
    (
        "migration_intent.action.record",
        MessageId::MigrationIntentAction,
        &[],
    ),
    (
        "migration_intent.confirm.title",
        MessageId::MigrationIntentConfirmTitle,
        &[],
    ),
    (
        "migration_intent.confirm.note",
        MessageId::MigrationIntentConfirmNote,
        &[],
    ),
    (
        "migration_intent.confirm.target_label",
        MessageId::MigrationIntentTargetLabel,
        &[],
    ),
    (
        "migration_intent.confirm.marker_label",
        MessageId::MigrationIntentMarkerLabel,
        &[],
    ),
    (
        "migration_intent.confirm.impact",
        MessageId::MigrationIntentImpact,
        &[],
    ),
    (
        "migration_intent.action.record_intent",
        MessageId::MigrationIntentConfirmAction,
        &[],
    ),
    (
        "migration_intent.running.title",
        MessageId::MigrationIntentRunningTitle,
        &[],
    ),
    (
        "migration_intent.running.message",
        MessageId::MigrationIntentRunningMessage,
        &[],
    ),
    (
        "migration_intent.running.cancel_requested",
        MessageId::MigrationIntentRunningCancelRequested,
        &[],
    ),
    (
        "migration_intent.outcome.recorded",
        MessageId::MigrationIntentOutcomeRecorded,
        &[],
    ),
    (
        "migration_intent.outcome.already_recorded",
        MessageId::MigrationIntentOutcomeAlreadyRecorded,
        &[],
    ),
    (
        "migration_intent.outcome.not_confirmed",
        MessageId::MigrationIntentOutcomeNotConfirmed,
        &[],
    ),
    (
        "migration_intent.outcome.not_recorded",
        MessageId::MigrationIntentOutcomeNotRecorded,
        &[],
    ),
    ("legacy_preview.title", MessageId::LegacyPreviewTitle, &[]),
    ("legacy_preview.note", MessageId::LegacyPreviewNote, &[]),
    (
        "legacy_preview.boundary",
        MessageId::LegacyPreviewBoundary,
        &[],
    ),
    (
        "legacy_preview.running.message",
        MessageId::LegacyPreviewRunningMessage,
        &[],
    ),
    ("legacy_preview.empty", MessageId::LegacyPreviewEmpty, &[]),
    (
        "legacy_preview.truncated",
        MessageId::LegacyPreviewTruncated,
        &[],
    ),
    (
        "legacy_preview.symlink_note",
        MessageId::LegacyPreviewSymlinkNote,
        &[],
    ),
    (
        "legacy_preview.special_note",
        MessageId::LegacyPreviewSpecialNote,
        &[],
    ),
    (
        "legacy_preview.size_overflow",
        MessageId::LegacyPreviewSizeOverflow,
        &[],
    ),
    ("reconciliation.title", MessageId::ReconciliationTitle, &[]),
    ("reconciliation.note", MessageId::ReconciliationNote, &[]),
    (
        "reconciliation.current_source_label",
        MessageId::ReconciliationCurrentSourceLabel,
        &[],
    ),
    (
        "reconciliation.current_target_label",
        MessageId::ReconciliationCurrentTargetLabel,
        &[],
    ),
    (
        "reconciliation.marker_label",
        MessageId::ReconciliationMarkerLabel,
        &[],
    ),
    (
        "reconciliation.running.message",
        MessageId::ReconciliationRunningMessage,
        &[],
    ),
    (
        "reconciliation.record_source_label",
        MessageId::ReconciliationRecordSourceLabel,
        &[],
    ),
    (
        "reconciliation.record_target_label",
        MessageId::ReconciliationRecordTargetLabel,
        &[],
    ),
    (
        "reconciliation.record_format",
        MessageId::ReconciliationRecordFormat,
        &["format"],
    ),
    (
        "reconciliation.record_confirmation",
        MessageId::ReconciliationRecordConfirmation,
        &["version"],
    ),
    (
        "reconciliation.action.copy_report",
        MessageId::ReconciliationCopyReview,
        &[],
    ),
    (
        "startup.label.legacy_folder_unverified",
        MessageId::StartupLegacyFolderUnverified,
        &[],
    ),
    (
        "startup.running_note.write",
        MessageId::StartupRunningNoteWrite,
        &[],
    ),
    (
        "startup.running_note.read",
        MessageId::StartupRunningNoteRead,
        &[],
    ),
];

fn message(id: MessageId, args: &[&str]) -> Message {
    match args {
        [] => Message::new(id),
        ["format"] => Message::with_text(id, "format", "pending_migration_intent schema 1"),
        ["version"] => Message::with_text(id, "version", "nko129-record-migration-intent-v1"),
        _ => panic!("unexpected args"),
    }
}

#[test]
fn startup_surfaces_ids_keys_args_and_noncritical_are_frozen() {
    let set = builtin_catalogs().unwrap();
    assert_eq!(IDS.len(), 37);
    for (key, id, args) in IDS {
        assert_eq!(id.key(), key);
        assert!(MessageId::ALL.contains(&id));
        assert_eq!(id.argument_names(), args, "{key}");
        assert!(!id.critical(), "{key}");
        let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
        let rendered = en.render(&message(id, args)).unwrap();
        assert!(
            !rendered.is_empty() && !rendered.contains('{'),
            "{key}: {rendered:?}"
        );
    }
}

#[test]
fn exact_six_language_copy_matches_every_new_id() {
    let set = builtin_catalogs().unwrap();
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let rows: Vec<(&str, Vec<&str>)> = EXACT_COPY
        .lines()
        .map(|line| {
            let mut parts = line.split('|');
            (parts.next().unwrap(), parts.collect())
        })
        .collect();
    assert_eq!(rows.len(), 37);
    for (key, id, args) in IDS {
        let (_, copies) = rows.iter().find(|(row, _)| *row == key).expect(key);
        for (locale, expected) in locales.iter().zip(copies) {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let expected = match args {
                ["format"] => expected.replace("{format}", "pending_migration_intent schema 1"),
                ["version"] => expected.replace("{version}", "nko129-record-migration-intent-v1"),
                _ => expected.to_string(),
            };
            assert_eq!(
                resolved.render(&message(id, args)).unwrap(),
                expected,
                "{locale} {key}"
            );
            assert!(!id.critical());
        }
    }
}

#[test]
fn record_text_arguments_are_single_pass_and_missing_uses_placeholder() {
    let set = builtin_catalogs().unwrap();
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    let value = "{format} \u{202e}";
    assert_eq!(
        en.render(&Message::with_text(
            MessageId::ReconciliationRecordFormat,
            "format",
            value
        ))
        .unwrap(),
        format!("Record format: {value}")
    );
    let value = "{version} \u{202e}";
    assert_eq!(
        en.render(&Message::with_text(
            MessageId::ReconciliationRecordConfirmation,
            "version",
            value
        ))
        .unwrap(),
        format!("Confirmation version: {value}")
    );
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
    for id in [
        MessageId::MigrationIntentAction,
        MessageId::LegacyPreviewEmpty,
    ] {
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned())
        );
    }
    assert_eq!(
        resolved.render(&Message::with_text(
            MessageId::ReconciliationRecordFormat,
            "format",
            "x"
        )),
        Ok("[unavailable]".to_owned())
    );
}
