use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, Diagnostic, LanguageTag, Message, MessageId, RawMessage,
};

const VERIFIED_PENDING_COPY: &str = r#"verified.entry.create|Create and use data folder…|创建并使用数据文件夹…|建立並使用資料資料夾…|データフォルダーを作成して使用…|데이터 폴더를 만들어 사용…|Crear y usar carpeta de datos…
verified.entry.verify|Verify and use data folder…|验证并使用数据文件夹…|驗證並使用資料資料夾…|データフォルダーを検証して使用…|데이터 폴더를 검증하고 사용…|Verificar y usar carpeta de datos…
verified.confirm.create_title|Create and use data folder|创建并使用数据文件夹|建立並使用資料資料夾|データフォルダーを作成して使用|데이터 폴더를 만들어 사용|Crear y usar carpeta de datos
verified.confirm.verify_title|Verify and use data folder|验证并使用数据文件夹|驗證並使用資料資料夾|データフォルダーを検証して使用|데이터 폴더를 검증하고 사용|Verificar y usar carpeta de datos
verified.confirm.create_impact|This creates only the empty data folder and its root record, then authorizes the folder for this session. No files are migrated or opened, and no settings, documents or services are connected.|此操作仅创建空数据文件夹及其根记录，然后为本次会话授权该文件夹。不会迁移或打开任何文件，也不会连接任何设置、文档或服务。|此操作僅建立空的資料資料夾及其根記錄，然後為本次工作階段授權此資料資料夾。不會遷移或開啟任何檔案，也不會連線任何設定、文件或服務。|空のデータフォルダーとそのルート記録のみを作成し、このセッション用にそのフォルダーを承認します。ファイルは移行も開かれもせず、設定、文書、サービスも接続しません。|빈 데이터 폴더와 루트 기록만 생성한 다음 이 세션에 대해 폴더를 승인합니다. 파일은 마이그레이션되거나 열리지 않으며, 설정, 문서 또는 서비스도 연결되지 않습니다.|Esto solo crea la carpeta de datos vacía y su registro raíz, y luego autoriza la carpeta para esta sesión. No se migran ni abren archivos, y no se conectan configuración, documentos ni servicios.
verified.confirm.verify_impact|This verifies the existing data folder record and authorizes it for this session. Nothing is created, overwritten or deleted, and no settings, documents or services are connected.|此操作验证现有数据文件夹记录，并为本次会话授权该文件夹。不会创建、覆盖或删除任何内容，也不会连接任何设置、文档或服务。|此操作驗證現有資料資料夾記錄，並為本次工作階段授權此資料資料夾。不會建立、覆寫或刪除任何內容，也不會連線任何設定、文件或服務。|既存のデータフォルダー記録を検証し、このセッション用にそのフォルダーを承認します。何も作成、上書き、削除されず、設定、文書、サービスも接続しません。|기존 데이터 폴더 기록을 검증하고 이 세션에 대해 폴더를 승인합니다. 아무것도 생성, 덮어쓰기 또는 삭제되지 않으며 설정, 문서 또는 서비스도 연결되지 않습니다.|Esto verifica el registro de la carpeta de datos existente y autoriza la carpeta para esta sesión. No se crea, sobrescribe ni elimina nada, y no se conectan configuración, documentos ni servicios.
verified.action.create_and_use|Create and use|创建并使用|建立並使用|作成して使用|만들어 사용|Crear y usar
verified.action.verify_and_use|Verify and use|验证并使用|驗證並使用|検証して使用|검증하고 사용|Verificar y usar
verified.running.title|Authorizing data folder|正在授权数据文件夹|正在授權資料資料夾|データフォルダーを承認中|데이터 폴더 승인 중|Autorizando carpeta de datos
verified.running.message|Authorizing the checked data folder for this session…|正在为本次会话授权已检查的数据文件夹…|正在為本次工作階段授權已檢查的資料資料夾…|確認済みのデータフォルダーをこのセッション用に承認しています…|확인된 데이터 폴더를 이 세션에 대해 승인하는 중…|Autorizando la carpeta de datos comprobada para esta sesión…
verified.running.cancel_requested|Cancellation requested; waiting for the authorization operation to stop…|已请求取消；正在等待授权操作停止…|已要求取消；正在等待授權操作停止…|キャンセルが要求されました。承認操作の停止を待っています…|취소가 요청되었습니다. 승인 작업이 중지되기를 기다리는 중…|Se solicitó la cancelación; esperando a que se detenga la operación de autorización…
verified.ready.status|Data folder authorized for this session. Settings, documents and services are not connected.|数据文件夹已为本次会话授权。设置、文档或服务尚未连接。|資料資料夾已為本次工作階段授權。設定、文件或服務尚未連線。|データフォルダーはこのセッション用に承認されました。設定、文書、サービスは接続されていません。|데이터 폴더가 이 세션에 대해 승인되었습니다. 설정, 문서 또는 서비스는 연결되지 않았습니다.|Carpeta de datos autorizada para esta sesión. No se han conectado configuración, documentos ni servicios.
verified.invalid.status|The data folder authorization is no longer current; settings, documents and services are not connected.|数据文件夹授权已不再有效；设置、文档或服务尚未连接。|資料資料夾授權已不再有效；設定、文件或服務尚未連線。|データフォルダーの承認は現在無効です。設定、文書、サービスは接続されていません。|데이터 폴더 승인이 더 이상 최신이 아닙니다. 설정, 문서 또는 서비스는 연결되지 않았습니다.|La autorización de la carpeta de datos ya no está vigente; no se han conectado configuración, documentos ni servicios.
verified.action.recheck|Check data folder again|再次检查数据文件夹|再次檢查資料資料夾|データフォルダーを再確認|데이터 폴더 다시 확인|Comprobar carpeta de datos de nuevo
startup.kind.authorized|authorized|已授权|已授權|承認済み|승인됨|autorizado
startup.kind.refused|refused|已拒绝|已拒絕|拒否|거부됨|rechazado
startup.kind.indeterminate|indeterminate|不确定|不確定|不確定|불확실|indeterminado
startup.kind.cancelled|cancelled|已取消|已取消|キャンセル済み|취소됨|cancelado
startup.pending.count|Pending opens: {count}|待打开的请求：{count}|待開啟的請求：{count}|保留中のオープン：{count}|대기 중인 열기: {count}|Aperturas pendientes: {count}
startup.pending.rejected_count|Command line rejected: {count} argument(s); nothing was queued.|命令行已拒绝 {count} 个参数；未排队任何内容。|命令列已拒絕 {count} 個參數；未排入任何內容。|コマンドライン引数 {count} 件を拒否しました。何もキューに入れていません。|명령줄 인수 {count}개가 거부되었습니다. 대기열에 추가된 항목이 없습니다.|Se rechazaron {count} argumento(s) de la línea de comandos; no se puso nada en cola.
startup.pending.first_id|First request ID: {id}|首个请求 ID：{id}|首個請求 ID：{id}|最初のリクエスト ID：{id}|첫 번째 요청 ID: {id}|ID de la primera solicitud: {id}
startup.pending.not_opened|Not opened yet — pending opens wait for a verified data root.|尚未打开 — 待打开的请求正在等待已验证的数据根。|尚未開啟 — 待開啟的請求正在等待已驗證的資料根。|まだ開いていません — 保留中のオープンは検証済みデータルートを待っています。|아직 열지 않음 — 대기 중인 열기는 검증된 데이터 루트를 기다립니다.|Aún no se ha abierto: las aperturas pendientes esperan una raíz de datos verificada.
startup.pending.root_unverified|Data root is not verified yet; no file has been read.|数据根尚未验证；尚未读取任何文件。|資料根尚未驗證；尚未讀取任何檔案。|データルートはまだ検証されていません。ファイルは読み取られていません。|데이터 루트가 아직 검증되지 않았습니다. 파일을 읽지 않았습니다.|La raíz de datos aún no está verificada; no se ha leído ningún archivo.
startup.pending.not_kept|Pending opens are not kept after exit.|待打开的请求在退出后不会保留。|待開啟的請求在結束後不會保留。|保留中のオープンは終了後に保持されません。|대기 중인 열기는 종료 후 유지되지 않습니다.|Las aperturas pendientes no se conservan después de salir.
startup.pending.cancel_first|Cancel first pending open|取消首个待打开请求|取消首個待開啟請求|最初の保留中のオープンをキャンセル|첫 번째 대기 중인 열기 취소|Cancelar la primera apertura pendiente"#;

const IDS: [(&str, MessageId, &[&str]); 25] = [
    ("verified.entry.create", MessageId::VerifiedCreateEntry, &[]),
    ("verified.entry.verify", MessageId::VerifiedVerifyEntry, &[]),
    (
        "verified.confirm.create_title",
        MessageId::VerifiedConfirmCreateTitle,
        &[],
    ),
    (
        "verified.confirm.verify_title",
        MessageId::VerifiedConfirmVerifyTitle,
        &[],
    ),
    (
        "verified.confirm.create_impact",
        MessageId::VerifiedConfirmCreateImpact,
        &[],
    ),
    (
        "verified.confirm.verify_impact",
        MessageId::VerifiedConfirmVerifyImpact,
        &[],
    ),
    (
        "verified.action.create_and_use",
        MessageId::VerifiedActionCreateAndUse,
        &[],
    ),
    (
        "verified.action.verify_and_use",
        MessageId::VerifiedActionVerifyAndUse,
        &[],
    ),
    (
        "verified.running.title",
        MessageId::VerifiedRunningTitle,
        &[],
    ),
    (
        "verified.running.message",
        MessageId::VerifiedRunningMessage,
        &[],
    ),
    (
        "verified.running.cancel_requested",
        MessageId::VerifiedRunningCancelRequested,
        &[],
    ),
    ("verified.ready.status", MessageId::VerifiedReadyStatus, &[]),
    (
        "verified.invalid.status",
        MessageId::VerifiedInvalidStatus,
        &[],
    ),
    ("verified.action.recheck", MessageId::VerifiedRecheck, &[]),
    (
        "startup.kind.authorized",
        MessageId::StartupKindAuthorized,
        &[],
    ),
    ("startup.kind.refused", MessageId::StartupKindRefused, &[]),
    (
        "startup.kind.indeterminate",
        MessageId::StartupKindIndeterminate,
        &[],
    ),
    (
        "startup.kind.cancelled",
        MessageId::StartupKindCancelled,
        &[],
    ),
    (
        "startup.pending.count",
        MessageId::StartupPendingCount,
        &["count"],
    ),
    (
        "startup.pending.rejected_count",
        MessageId::StartupPendingRejectedCount,
        &["count"],
    ),
    (
        "startup.pending.first_id",
        MessageId::StartupPendingFirstId,
        &["id"],
    ),
    (
        "startup.pending.not_opened",
        MessageId::StartupPendingNotOpened,
        &[],
    ),
    (
        "startup.pending.root_unverified",
        MessageId::StartupPendingRootUnverified,
        &[],
    ),
    (
        "startup.pending.not_kept",
        MessageId::StartupPendingNotKept,
        &[],
    ),
    (
        "startup.pending.cancel_first",
        MessageId::StartupPendingCancelFirst,
        &[],
    ),
];

fn message(id: MessageId, args: &[&str]) -> Message {
    match args {
        [] => Message::new(id),
        ["count"] => Message::with_text(id, "count", "7"),
        ["id"] => Message::with_text(id, "id", "3"),
        _ => panic!("unexpected args"),
    }
}

#[test]
fn verified_and_pending_copy_are_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let rows: Vec<(&str, Vec<&str>)> = VERIFIED_PENDING_COPY
        .lines()
        .map(|line| {
            let mut parts = line.split('|');
            (parts.next().expect("key"), parts.collect())
        })
        .collect();
    assert_eq!(rows.len(), IDS.len());
    for (key, id, args) in IDS {
        assert_eq!(id.key(), key);
        assert!(MessageId::ALL.contains(&id));
        assert_eq!(id.argument_names(), args, "{key}");
        assert!(!id.critical(), "{key}");
        let (_, copies) = rows.iter().find(|(row_key, _)| *row_key == key).expect(key);
        assert_eq!(copies.len(), 6, "{key}");
        for (locale, expected) in locales.iter().zip(copies) {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let rendered = resolved.render(&message(id, args)).unwrap();
            let expected = match args {
                ["count"] => expected.replace("{count}", "7"),
                ["id"] => expected.replace("{id}", "3"),
                _ => (*expected).to_owned(),
            };
            assert_eq!(rendered, expected, "{locale} {key}");
        }
    }
}

#[test]
fn pending_text_arguments_are_single_pass_text_and_preserve_tricky_values() {
    let set = builtin_catalogs().unwrap();
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    for value in ["{count}", "{id}", "\u{202e}7", "a|b"] {
        let rendered = en
            .render(&Message::with_text(
                MessageId::StartupPendingCount,
                "count",
                value,
            ))
            .unwrap();
        assert_eq!(rendered, format!("Pending opens: {value}"));
    }
    let value = "{id} \u{202e}";
    let rendered = en
        .render(&Message::with_text(
            MessageId::StartupPendingFirstId,
            "id",
            value,
        ))
        .unwrap();
    assert_eq!(rendered, format!("First request ID: {value}"));
    assert!(
        en.render(&Message::with_text(
            MessageId::StartupPendingCount,
            "wrong",
            "7",
        ))
        .is_err()
    );
    assert!(
        en.render(&Message::with_text(
            MessageId::StartupPendingFirstId,
            "id",
            "3",
        ))
        .unwrap()
        .contains("3")
    );
}

#[test]
fn new_copy_is_noncritical_placeholder_and_has_no_stray_braces() {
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
    for (_, id, args) in IDS {
        assert_eq!(
            resolved.render(&message(id, args)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
    }
    assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
        diagnostic,
        Diagnostic::MissingMessage {
            id: MessageId::StartupPendingCount,
            ..
        }
    )));
    let set = builtin_catalogs().unwrap();
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
        for (_, id, args) in IDS {
            let rendered = resolved.render(&message(id, args)).unwrap();
            assert!(
                !rendered.contains('{') && !rendered.contains('}'),
                "{locale} {id:?}: {rendered:?}"
            );
        }
    }
}

#[test]
fn reused_ids_remain_unchanged() {
    let set = builtin_catalogs().unwrap();
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    for (id, key, text, critical) in [
        (MessageId::Close, "action.close", "Close", true),
        (
            MessageId::DataLocationRetry,
            "data_location.action.retry",
            "Retry",
            false,
        ),
        (
            MessageId::DataLocationCancel,
            "data_location.action.cancel",
            "Cancel",
            false,
        ),
        (
            MessageId::StartupKindMayHaveChanged,
            "startup.kind.may_have_changed",
            "may-have-changed",
            false,
        ),
        (
            MessageId::StartupKindStale,
            "startup.kind.stale",
            "stale",
            false,
        ),
        (
            MessageId::StartupKindBusy,
            "startup.kind.busy",
            "busy",
            false,
        ),
        (
            MessageId::StartupKindRejected,
            "startup.kind.rejected",
            "rejected",
            false,
        ),
    ] {
        assert_eq!(id.key(), key);
        assert_eq!(id.critical(), critical);
        assert_eq!(en.render(&Message::new(id)).unwrap(), text);
    }
    assert_eq!(
        set.resolve(&LanguageTag::parse("ja").unwrap())
            .unwrap()
            .render(&Message::new(MessageId::StartupKindBusy))
            .unwrap(),
        "ビジー"
    );
}
