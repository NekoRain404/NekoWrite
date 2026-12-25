use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: &str = r#"data_location.summary.checking|Checking data locations…|正在检查数据位置…|正在檢查資料位置…|データの保存場所を確認しています…|데이터 위치 확인 중…|Comprobando las ubicaciones de datos…
data_location.summary.indeterminate|Cannot determine migration status. Nothing was changed.|无法确定迁移状态。未更改任何内容。|無法判斷遷移狀態。未變更任何內容。|移行状態を判断できません。何も変更されていません。|마이그레이션 상태를 확인할 수 없습니다. 아무것도 변경되지 않았습니다.|No se puede determinar el estado de la migración. No se cambió nada.
data_location.summary.reconciliation_required|A migration may be unfinished. Reconcile before proceeding.|迁移可能尚未完成。请先对账再继续。|遷移可能尚未完成。請先對帳再繼續。|移行が完了していない可能性があります。続行する前に照合してください。|마이그레이션이 완료되지 않았을 수 있습니다. 계속하기 전에 조정하세요.|Es posible que una migración no haya terminado. Reconcilia antes de continuar.
data_location.summary.conflict_check_required|Both locations exist. Verify them before any migration.|两个位置都存在。进行任何迁移前请先验证。|兩個位置都存在。進行任何遷移前請先驗證。|両方の保存場所が存在します。移行する前に確認してください。|두 위치가 모두 존재합니다. 마이그레이션 전에 확인하세요.|Ambas ubicaciones existen. Verifícalas antes de cualquier migración.
data_location.summary.new_location_needs_verification|The proposed location exists and still needs verification.|拟议位置存在，仍需验证。|擬議位置存在，仍需驗證。|提案された保存場所は存在しますが、まだ検証が必要です。|제안된 위치가 존재하며 아직 검증이 필요합니다.|La ubicación propuesta existe y aún necesita verificación.
data_location.summary.legacy_location_needs_migration_review|Review migration from the legacy location to the proposed location. Nothing will be copied now.|请查看从旧位置到拟议位置的迁移。现在不会复制任何内容。|請檢視從舊位置到擬議位置的遷移。現在不會複製任何內容。|旧保存場所から提案された保存場所への移行を確認してください。現在は何もコピーされません。|레거시 위치에서 제안된 위치로의 마이그레이션을 검토하세요. 지금은 아무것도 복사되지 않습니다.|Revisa la migración de la ubicación heredada a la ubicación propuesta. Ahora no se copiará nada.
data_location.summary.checked_targets_absent|None of the checked entries were found. Other data may still exist.|未找到任何已检查的条目。其他数据可能仍然存在。|找不到任何已檢查的項目。其他資料可能仍然存在。|確認した項目は見つかりませんでした。他のデータが存在する可能性があります。|확인한 항목을 찾지 못했습니다. 다른 데이터가 여전히 있을 수 있습니다.|No se encontró ninguna de las entradas comprobadas. Otros datos pueden existir todavía.
data_location.row.configuration|Data location configuration|数据位置配置|資料位置設定|データの保存場所の設定|데이터 위치 구성|Configuración de ubicaciones de datos
data_location.row.nekooffice|NekoOffice data location (XDG_DATA_HOME/nekooffice)|NekoOffice 数据位置（XDG_DATA_HOME/nekooffice）|NekoOffice 資料位置（XDG_DATA_HOME/nekooffice）|NekoOffice のデータ保存場所（XDG_DATA_HOME/nekooffice）|NekoOffice 데이터 위치(XDG_DATA_HOME/nekooffice)|Ubicación de datos de NekoOffice (XDG_DATA_HOME/nekooffice)
data_location.row.legacy|Legacy NekoOffice data location (XDG_DATA_HOME/dev.nekowite.app)|旧版 NekoOffice 数据位置（XDG_DATA_HOME/dev.nekowite.app）|舊版 NekoOffice 資料位置（XDG_DATA_HOME/dev.nekowite.app）|旧 NekoOffice のデータ保存場所（XDG_DATA_HOME/dev.nekowite.app）|레거시 NekoOffice 데이터 위치(XDG_DATA_HOME/dev.nekowite.app)|Ubicación de datos heredada de NekoOffice (XDG_DATA_HOME/dev.nekowite.app)
data_location.row.migration_marker|Pending migration intent marker (XDG_DATA_HOME/nekooffice.migration)|待处理迁移意图标记（XDG_DATA_HOME/nekooffice.migration）|待處理遷移意圖標記（XDG_DATA_HOME/nekooffice.migration）|保留中の移行意図マーカー（XDG_DATA_HOME/nekooffice.migration）|대기 중인 마이그레이션 의도 마커(XDG_DATA_HOME/nekooffice.migration)|Marcador de intención de migración pendiente (XDG_DATA_HOME/nekooffice.migration)
data_location.action.copy_report|Copy check report|复制检查报告|複製檢查報告|チェックレポートをコピー|확인 보고서 복사|Copiar informe de comprobación
data_location.copy.pending|Requesting the clipboard copy…|正在请求复制到剪贴板…|正在要求複製到剪貼簿…|クリップボードへのコピーを要求しています…|클립보드 복사 요청 중…|Solicitando la copia al portapapeles…
data_location.copy.status.written|Report copied to the clipboard.|报告已复制到剪贴板。|報告已複製到剪貼簿。|レポートをクリップボードにコピーしました。|보고서가 클립보드에 복사되었습니다.|Informe copiado al portapapeles.
data_location.copy.status.requested|Clipboard copy requested; the platform does not confirm whether the clipboard accepted it.|已请求复制到剪贴板；平台不会确认剪贴板是否已接收。|已要求複製到剪貼簿；平台不會確認剪貼簿是否已接受。|クリップボードへのコピーを要求しました。プラットフォームはクリップボードが受け取ったかどうかを確認しません。|클립보드 복사가 요청되었습니다. 플랫폼은 클립보드가 이를 수락했는지 확인하지 않습니다.|Se solicitó la copia al portapapeles; la plataforma no confirma si el portapapeles la aceptó.
data_location.copy.error.clipboard_refused|The clipboard refused the copy; no report was copied.|剪贴板拒绝了复制；未复制任何报告。|剪貼簿拒絕了複製；未複製任何報告。|クリップボードがコピーを拒否しました。レポートはコピーされていません。|클립보드가 복사를 거부했습니다. 보고서가 복사되지 않았습니다.|El portapapeles rechazó la copia; no se copió ningún informe.
data_location.copy.error.ticket_exhausted|Could not copy the report because the in-memory ticket is exhausted.|内存中的票据已耗尽，无法复制报告。|記憶體中的票據已耗盡，無法複製報告。|メモリ内のチケットを使い切ったため、レポートをコピーできませんでした。|메모리 내 티켓이 소진되어 보고서를 복사할 수 없습니다.|No se pudo copiar el informe porque el ticket en memoria está agotado.
data_location.copy.error.no_report|No completed report is available to copy.|没有可复制的已完成报告。|沒有可複製的已完成報告。|コピーできる完了済みのレポートがありません。|복사할 수 있는 완료된 보고서가 없습니다.|No hay ningún informe completado disponible para copiar."#;

const REUSED_TABLE: &str = r#"reconciliation.action.copy_report|Copy review report|复制查看报告|複製檢視報告|レビューレポートをコピー|검토 보고서 복사|Copiar informe de revisión
action.close|Close|关闭|關閉|閉じる|닫기|Cerrar
data_location.status.checking|checking|检查中|檢查中|確認中|확인 중|comprobando
data_location.status.absent|absent|不存在|不存在|存在しない|없음|ausente
data_location.status.present_unverified|present-unverified|存在（未验证）|存在（未驗證）|存在（未検証）|있음(미검증)|presente sin verificar
data_location.status.failed|failed|失败|失敗|失敗|실패|fallido
data_location.action.retry|Retry|重试|重試|再試行|다시 시도|Reintentar
data_location.action.cancel|Cancel|取消|取消|キャンセル|취소|Cancelar"#;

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

fn assert_table(table: &str, count: usize, must_be_noncritical: bool) {
    let mut keys = std::collections::BTreeSet::new();
    let mut rows = 0;
    for row in table.lines() {
        let cells: Vec<&str> = row.split('|').collect();
        assert_eq!(cells.len(), 7, "row shape: {row}");
        let id = id_for_key(cells[0]);
        assert!(keys.insert(cells[0]), "duplicate key {}", cells[0]);
        assert!(id.argument_names().is_empty(), "{:?} args", id);
        assert!(!id.plural(), "{:?} plural", id);
        if must_be_noncritical {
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
fn data_location_check_copy_is_exact_in_six_locales() {
    assert_table(TABLE, 18, true);
    assert_eq!(
        MessageId::ALL
            .iter()
            .filter(|id| id.key().starts_with("data_location."))
            .count(),
        27
    );
}

#[test]
fn reused_ids_keep_existing_key_copy_and_criticality() {
    assert_table(REUSED_TABLE, 8, false);
    assert!(MessageId::Close.critical());
    assert!(!MessageId::ReconciliationCopyReview.critical());
    assert!(!MessageId::DataLocationStatusChecking.critical());
    assert_eq!(
        resolved("ja")
            .render(&Message::new(MessageId::ReconciliationCopyReview))
            .unwrap(),
        "レビューレポートをコピー"
    );
}
