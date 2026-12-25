use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogError, CatalogSet, LanguageTag, Message, MessageId, PluralBranch,
    PluralCategory, RawMessage,
};

const ONE: [PluralBranch; 1] = [PluralBranch::new(
    PluralCategory::One,
    "{count} item selected",
)];
const OTHER: [PluralBranch; 1] = [PluralBranch::new(
    PluralCategory::Other,
    "{count} items selected",
)];
const BAD: [PluralBranch; 1] = [PluralBranch::new(
    PluralCategory::Other,
    "{n} items selected",
)];

#[test]
fn all_slice_ids_are_complete_in_six_builtin_catalogs() {
    let set = builtin_catalogs().expect("builtins validate");
    assert_eq!(set.locales().count(), 6);
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let tag = LanguageTag::parse(locale).unwrap();
        let catalog = set.exact(&tag).unwrap();
        for id in MessageId::ALL {
            assert!(catalog.contains(*id), "{locale} missing {id:?}");
        }
    }
}

#[test]
fn duplicate_ids_bad_templates_and_arguments_are_fatal() {
    let locale = LanguageTag::parse("en").unwrap();
    assert!(matches!(
        Catalog::new(
            locale.clone(),
            1,
            &[
                RawMessage::plain(MessageId::Close, "Close"),
                RawMessage::plain(MessageId::Close, "Again"),
            ],
        ),
        Err(CatalogError::DuplicateId(MessageId::Close))
    ));
    assert!(matches!(
        Catalog::new(
            locale.clone(),
            1,
            &[RawMessage::plain(MessageId::Close, "Close {")]
        ),
        Err(CatalogError::BadTemplate(_))
    ));
    assert!(matches!(
        Catalog::new(
            locale.clone(),
            1,
            &[RawMessage::plain(
                MessageId::LanguageUnknownOption,
                "Other {wrong}"
            )]
        ),
        Err(CatalogError::ArgumentMismatch(
            MessageId::LanguageUnknownOption
        ))
    ));
    assert!(matches!(
        Catalog::new(locale, 2, &[]),
        Err(CatalogError::UnsupportedVersion(2))
    ));
}

#[test]
fn plural_requires_other_and_branches_validate() {
    let locale = LanguageTag::parse("en").unwrap();
    assert!(matches!(
        Catalog::new(
            locale.clone(),
            1,
            &[RawMessage::plural(MessageId::SelectionCount, &ONE)]
        ),
        Err(CatalogError::MissingOther(MessageId::SelectionCount))
    ));
    assert!(
        Catalog::new(
            locale.clone(),
            1,
            &[RawMessage::plural(MessageId::SelectionCount, &OTHER)]
        )
        .is_ok()
    );
    assert!(matches!(
        Catalog::new(
            locale,
            1,
            &[RawMessage::plural(MessageId::SelectionCount, &BAD)]
        ),
        Err(CatalogError::ArgumentMismatch(MessageId::SelectionCount))
    ));
}

#[test]
fn builtins_have_expected_plural_categories() {
    let set = builtin_catalogs().unwrap();
    for (locale, count, expected) in [
        ("en", 1, "1 item selected"),
        ("en", 0, "0 items selected"),
        ("es", 1, "1 elemento seleccionado"),
        ("es", 2, "2 elementos seleccionados"),
        ("es", 1_000_000, "1000000 elementos seleccionados"),
        ("en", -1, "-1 items selected"),
        ("es", -1, "-1 elementos seleccionados"),
        ("zh-CN", 1, "已选择 1 项"),
        ("zh-TW", 2, "已選取 2 項"),
        ("ja", 1, "1 件選択中"),
        ("ko", 2, "2개 선택됨"),
    ] {
        let resolved = set
            .resolve_system_candidates(&[LanguageTag::parse(locale).unwrap()])
            .unwrap();
        assert_eq!(
            resolved
                .render(&Message::count(MessageId::SelectionCount, count))
                .unwrap(),
            expected,
            "{locale}/{count}"
        );
    }
}

#[test]
fn catalog_set_rejects_duplicate_locales() {
    let en = LanguageTag::parse("en").unwrap();
    let first = Catalog::new(en.clone(), 1, &[]).unwrap();
    let second = Catalog::new(en, 1, &[]).unwrap();
    assert!(CatalogSet::from_catalogs(vec![first, second]).is_err());
}

const ES_OTHER_ONLY: [PluralBranch; 1] = [PluralBranch::new(
    PluralCategory::Other,
    "{count} elementos (otro)",
)];

#[test]
fn plural_category_is_computed_by_the_catalog_that_supplies_the_template() {
    let en_set = builtin_catalogs().unwrap();
    let en = en_set
        .exact(&LanguageTag::parse("en").unwrap())
        .unwrap()
        .clone();
    let es = Catalog::new(
        LanguageTag::parse("es").unwrap(),
        1,
        &[RawMessage::plural(
            MessageId::SelectionCount,
            &ES_OTHER_ONLY,
        )],
    )
    .unwrap();
    let set = CatalogSet::from_catalogs(vec![en.clone(), es.clone()]).unwrap();
    let resolved_es = set
        .resolve_system_candidates(&[LanguageTag::parse("es").unwrap()])
        .unwrap();
    for count in [0, 1, 2, 5, 11, 21, 100, 1_000_000] {
        assert_eq!(
            resolved_es
                .render(&Message::count(MessageId::SelectionCount, count))
                .unwrap(),
            format!("{count} elementos (otro)"),
            "missing Spanish category uses that catalog's other"
        );
    }

    let zh = Catalog::new(LanguageTag::parse("zh-CN").unwrap(), 1, &[]).unwrap();
    let set = CatalogSet::from_catalogs(vec![en, zh]).unwrap();
    let resolved_zh = set
        .resolve_system_candidates(&[LanguageTag::parse("zh-CN").unwrap()])
        .unwrap();
    assert_eq!(
        resolved_zh
            .render(&Message::count(MessageId::SelectionCount, 1))
            .unwrap(),
        "1 item selected"
    );
    assert_eq!(
        resolved_zh
            .render(&Message::count(MessageId::SelectionCount, 2))
            .unwrap(),
        "2 items selected"
    );
}

#[test]
fn frozen_integer_plural_categories_cover_boundary_counts() {
    let set = builtin_catalogs().unwrap();
    let render = |locale: &str, count| {
        set.resolve_system_candidates(&[LanguageTag::parse(locale).unwrap()])
            .unwrap()
            .render(&Message::count(MessageId::SelectionCount, count))
            .unwrap()
    };
    assert_eq!(render("en", 1), "1 item selected");
    assert_eq!(render("en", 21), "21 items selected");
    assert_eq!(render("es", 1), "1 elemento seleccionado");
    assert_eq!(render("es", 1_000_000), "1000000 elementos seleccionados");
    assert_eq!(render("en", -1), "-1 items selected");
    assert_eq!(render("es", -1), "-1 elementos seleccionados");
    assert_eq!(render("es", -1_000_000), "-1000000 elementos seleccionados");
    assert_eq!(render("zh-CN", 11), "已选择 11 项");
    assert_eq!(render("ja", 21), "21 件選択中");
}

#[test]
fn frozen_trash_copy_is_exact_in_english_and_complete_in_all_six_locales() {
    use nekooffice_localization::Message;
    let set = builtin_catalogs().expect("builtins validate");
    let en = set
        .resolve(&LanguageTag::parse("en").unwrap())
        .expect("english");
    let text = |id: MessageId, arg: Option<&str>| match arg {
        Some(arg) => en
            .render(&Message::with_text(
                id,
                id.argument_name().unwrap_or("name"),
                arg,
            ))
            .expect("render argument message"),
        None => en.render(&Message::new(id)).expect("render static message"),
    };
    assert_eq!(text(MessageId::TrashOpen, None), "Recycle Bin…");
    assert_eq!(text(MessageId::TrashMoveOpen, None), "Move to Recycle Bin…");
    assert_eq!(
        text(MessageId::TrashMoveConfirmTitle, Some("n.md")),
        "Move “n.md” to Recycle Bin?"
    );
    assert_eq!(
        en.render(&Message::with_text(
            MessageId::TrashMoveConfirmDescription,
            "vault",
            "this data folder"
        ))
        .unwrap(),
        "It will leave this data folder and stay recoverable until you delete it permanently."
    );
    assert_eq!(
        text(MessageId::TrashMoveConfirm, None),
        "Move to Recycle Bin"
    );
    assert_eq!(text(MessageId::TrashCancel, None), "Cancel");
    assert_eq!(
        text(MessageId::TrashDirtyTitle, Some("n.md")),
        "Save changes before moving “n.md” to Recycle Bin?"
    );
    assert_eq!(text(MessageId::TrashSaveAndMove, None), "Save and Move");
    assert_eq!(
        text(MessageId::TrashDiscardAndMove, None),
        "Discard and Move"
    );
    assert_eq!(
        text(MessageId::TrashSaveFailed, None),
        "Couldn’t save. The document was not moved."
    );
    assert_eq!(text(MessageId::TrashMoving, None), "Moving to Recycle Bin…");
    assert_eq!(
        text(MessageId::TrashCheckingTitle, Some("n.md")),
        "Checking whether “n.md” was moved…"
    );
    assert_eq!(
        text(MessageId::TrashSourceChanged, None),
        "This file changed on disk. Nothing was moved. Review it, then try again."
    );
    assert_eq!(
        text(MessageId::TrashRestoreOccupied, Some("n.md")),
        "Can’t restore “n.md” because its original location is occupied. Nothing was overwritten."
    );
    assert_eq!(
        text(MessageId::TrashRestoreUnavailable, None),
        "Open the vault that contains this document to restore it."
    );
    assert_eq!(
        text(MessageId::TrashDeleteTitle, Some("n.md")),
        "Delete “n.md” permanently?"
    );
    assert_eq!(
        text(MessageId::TrashDeleteDescription, None),
        "This cannot be undone."
    );
    assert_eq!(
        text(MessageId::TrashDeleteConfirm, None),
        "Delete Permanently"
    );
    assert_eq!(
        text(MessageId::TrashDeleteFailed, Some("n.md")),
        "Couldn’t delete “n.md”. It is still in Recycle Bin."
    );
    assert_eq!(
        text(MessageId::TrashEmptyTitle, None),
        "Recycle Bin is empty"
    );
    assert_eq!(
        text(MessageId::TrashEmptyDescription, None),
        "Deleted documents stay here until you delete them permanently."
    );
    assert_eq!(
        text(MessageId::TrashNeedsAttentionReason, Some("bad")),
        "Needs attention: bad"
    );
    assert_eq!(
        text(MessageId::TrashRestoreSuccess, Some("n.md")),
        "Restored “n.md” to its original location."
    );
    assert_eq!(
        text(MessageId::TrashDeleteSuccess, Some("n.md")),
        "Deleted “n.md” permanently."
    );
    assert_eq!(
        text(MessageId::TrashMoveUnavailableOutsideRoot, None),
        "Move to Recycle Bin is unavailable for files outside the authorized data folder."
    );
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let resolved = set
            .resolve(&LanguageTag::parse(locale).unwrap())
            .expect(locale);
        for id in MessageId::ALL {
            if !id.argument_names().is_empty() {
                let message = if *id == MessageId::SelectionCount {
                    Message::count(*id, 1)
                } else {
                    Message {
                        id: *id,
                        args: id
                            .argument_names()
                            .iter()
                            .map(|name| {
                                (
                                    *name,
                                    nekooffice_localization::MessageArg::Text("示例".to_owned()),
                                )
                            })
                            .collect(),
                    }
                };
                let rendered = resolved.render(&message).expect(locale);
                assert!(
                    !rendered.is_empty() && !rendered.contains('{'),
                    "{locale} rendered {id:?} badly: {rendered:?}"
                );
            } else {
                let rendered = resolved.render(&Message::new(*id)).expect(locale);
                assert!(!rendered.is_empty(), "{locale} empty {id:?}");
            }
        }
    }
}

#[test]
fn check_data_locations_slice_is_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let ids = [
        (
            MessageId::HomeCheckDataLocations,
            "home.check_data_locations",
        ),
        (MessageId::DataLocationCheckNote, "data_location.check.note"),
        (
            MessageId::DataLocationStatusChecking,
            "data_location.status.checking",
        ),
        (
            MessageId::DataLocationStatusAbsent,
            "data_location.status.absent",
        ),
        (
            MessageId::DataLocationStatusPresentUnverified,
            "data_location.status.present_unverified",
        ),
        (
            MessageId::DataLocationStatusFailed,
            "data_location.status.failed",
        ),
        (
            MessageId::DataLocationPreviewLegacy,
            "data_location.action.preview_legacy",
        ),
        (
            MessageId::DataLocationReviewIntent,
            "data_location.action.review_intent",
        ),
        (MessageId::DataLocationRetry, "data_location.action.retry"),
        (MessageId::DataLocationCancel, "data_location.action.cancel"),
    ];
    let exact: [(&str, [&str; 6]); 10] = [
        (
            "Check data locations",
            [
                "检查数据位置",
                "檢查資料位置",
                "データの保存場所を確認",
                "데이터 위치 확인",
                "Comprobar ubicaciones de datos",
                "",
            ],
        ),
        (
            "Read-only check of the two proposed data locations and the pending migration intent marker. Nothing is selected, verified, created, or migrated.",
            [
                "对两个拟议数据位置和待处理迁移意图标记进行只读检查。不会选择、验证、创建或迁移任何内容。",
                "對兩個擬議資料位置與待處理的遷移意圖標記進行唯讀檢查。不會選取、驗證、建立或遷移任何內容。",
                "提案された 2 つのデータの保存場所と保留中の移行意図マーカーを読み取り専用で確認します。選択、検証、作成、移行は一切行いません。",
                "제안된 두 데이터 위치와 대기 중인 마이그레이션 의도 마커를 읽기 전용으로 확인합니다. 아무것도 선택, 검증, 생성 또는 마이그레이션되지 않습니다.",
                "Comprobación de solo lectura de las dos ubicaciones de datos propuestas y del marcador de intención de migración pendiente. No se selecciona, verifica, crea ni migra nada.",
                "",
            ],
        ),
        (
            "checking",
            ["检查中", "檢查中", "確認中", "확인 중", "comprobando", ""],
        ),
        (
            "absent",
            ["不存在", "不存在", "存在しない", "없음", "ausente", ""],
        ),
        (
            "present-unverified",
            [
                "存在（未验证）",
                "存在（未驗證）",
                "存在（未検証）",
                "있음(미검증)",
                "presente sin verificar",
                "",
            ],
        ),
        ("failed", ["失败", "失敗", "失敗", "실패", "fallido", ""]),
        (
            "Preview legacy data (read-only)",
            [
                "预览旧数据（只读）",
                "預覽舊資料（唯讀）",
                "旧データをプレビュー（読み取り専用）",
                "레거시 데이터 미리 보기(읽기 전용)",
                "Vista previa de datos heredados (solo lectura)",
                "",
            ],
        ),
        (
            "Review pending migration intent (read-only)",
            [
                "查看待处理迁移意图（只读）",
                "檢視待處理遷移意圖（唯讀）",
                "保留中の移行意図を確認（読み取り専用）",
                "대기 중인 마이그레이션 의도 검토(읽기 전용)",
                "Revisar intención de migración pendiente (solo lectura)",
                "",
            ],
        ),
        (
            "Retry",
            ["重试", "重試", "再試行", "다시 시도", "Reintentar", ""],
        ),
        (
            "Cancel",
            ["取消", "取消", "キャンセル", "취소", "Cancelar", ""],
        ),
    ];
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    for (index, (id, key)) in ids.iter().enumerate() {
        assert!(MessageId::ALL.contains(id));
        assert_eq!(id.key(), *key);
        assert!(id.argument_names().is_empty(), "{id:?}");
        assert!(!id.critical(), "{id:?}");
        for (locale_index, locale) in locales.iter().enumerate() {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let expected = if locale_index == 0 {
                exact[index].0
            } else {
                exact[index].1[locale_index - 1]
            };
            assert_eq!(
                resolved.render(&Message::new(*id)).unwrap(),
                expected,
                "{locale} {key}"
            );
        }
    }
    assert_eq!(MessageId::Close.key(), "action.close");
    assert!(MessageId::Close.critical());
    let en = set.resolve(&LanguageTag::parse("en").unwrap()).unwrap();
    assert_eq!(en.render(&Message::new(MessageId::Close)).unwrap(), "Close");
}

#[test]
fn tex_source_tab_copy_keys_and_noncritical_policy_are_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let cases: [(MessageId, &str, [&str; 6]); 6] = [
        (
            MessageId::HomeNewLatex,
            "home.new_latex",
            [
                "New LaTeX document",
                "新建 LaTeX 文档",
                "新建 LaTeX 文件",
                "新しい LaTeX 文書",
                "새 LaTeX 문서",
                "Nuevo documento LaTeX",
            ],
        ),
        (
            MessageId::TexTabTitle,
            "tex.tab_title",
            [
                "Untitled LaTeX",
                "未命名 LaTeX",
                "未命名 LaTeX",
                "無題の LaTeX",
                "제목 없는 LaTeX",
                "LaTeX sin título",
            ],
        ),
        (
            MessageId::TexEditorLabel,
            "tex.editor_label",
            [
                "LaTeX source",
                "LaTeX 源码",
                "LaTeX 原始碼",
                "LaTeX ソース",
                "LaTeX 소스",
                "Código fuente de LaTeX",
            ],
        ),
        (
            MessageId::TexSourceBadge,
            "tex.source_badge",
            [
                "LaTeX source — memory only",
                "LaTeX 源码 — 仅内存",
                "LaTeX 原始碼 — 僅存於記憶體",
                "LaTeX ソース — メモリのみ",
                "LaTeX 소스 — 메모리 전용",
                "Código fuente de LaTeX — solo en memoria",
            ],
        ),
        (
            MessageId::TexUndo,
            "tex.undo",
            [
                "Undo LaTeX edit",
                "撤销 LaTeX 编辑",
                "復原 LaTeX 編輯",
                "LaTeX の編集を元に戻す",
                "LaTeX 편집 실행 취소",
                "Deshacer edición de LaTeX",
            ],
        ),
        (
            MessageId::TexRedo,
            "tex.redo",
            [
                "Redo LaTeX edit",
                "重做 LaTeX 编辑",
                "重做 LaTeX 編輯",
                "LaTeX の編集をやり直す",
                "LaTeX 편집 다시 실행",
                "Rehacer edición de LaTeX",
            ],
        ),
    ];
    for (id, key, expected) in cases {
        assert_eq!(id.key(), key);
        assert!(!id.critical(), "{id:?} must remain non-critical");
        assert!(id.argument_names().is_empty(), "{id:?} takes no arguments");
        for (locale, copy) in locales.iter().zip(expected) {
            let resolved = set
                .resolve(&LanguageTag::parse(locale).unwrap())
                .expect("resolve locale");
            assert_eq!(
                resolved
                    .render(&Message::new(id))
                    .expect("render static copy"),
                copy,
                "{key} in {locale}"
            );
        }
    }
}

const STARTUP_COPY: &str = r#"startup.entry.create_empty|Create empty data folder…|创建空数据文件夹…|建立空的資料資料夾…|空のデータフォルダーを作成…|빈 데이터 폴더 만들기…|Crear carpeta de datos vacía…
startup.entry.observe_existing|Observe existing data folder…|观察现有数据文件夹…|觀察現有的資料資料夾…|既存のデータフォルダーを観察…|기존 데이터 폴더 관찰…|Observar la carpeta de datos existente…
startup.action.confirm|Confirm|确认|確認|確認|확인|Confirmar
startup.action.retry_check|Retry check|重试检查|重試檢查|確認を再試行|확인 다시 시도|Reintentar comprobación
startup.action.cancel_check|Cancel check|取消检查|取消檢查|確認をキャンセル|확인 취소|Cancelar comprobación
startup.create.title|Create empty data folder|创建空数据文件夹|建立空的資料資料夾|空のデータフォルダーを作成|빈 데이터 폴더 만들기|Crear carpeta de datos vacía
startup.create.note|Only the checked locations and one bounded target are shown. Nothing is opened or connected.|仅显示已检查的位置和一个受限目标。不会打开或连接任何内容。|僅顯示已檢查的位置與一個受限目標。不會開啟或連線任何內容。|確認済みの保存場所と 1 つの限られたターゲットのみを表示します。何も開かず、接続しません。|확인된 위치와 제한된 대상 하나만 표시됩니다. 아무것도 열거나 연결하지 않습니다.|Solo se muestran las ubicaciones comprobadas y un único destino acotado. No se abre ni se conecta nada.
startup.create.single_target|Single target|单个目标|單一目標|単一のターゲット|단일 대상|Destino único
startup.create.impact|This creates only the empty folder and its root record. No files are opened, no migration runs, and no settings, documents or services are connected.|此操作仅创建空文件夹及其根记录。不会打开任何文件、运行迁移，也不会连接任何设置、文档或服务。|此操作僅建立空資料資料夾及其根記錄。不會開啟任何檔案、執行遷移，也不會連線任何設定、文件或服務。|空のフォルダーとそのルート記録のみを作成します。ファイルは開かず、移行も実行せず、設定、文書、サービスも接続しません。|빈 폴더와 루트 기록만 생성합니다. 파일을 열지 않고 마이그레이션을 실행하지 않으며, 설정, 문서 또는 서비스도 연결하지 않습니다.|Esto solo crea la carpeta vacía y su registro raíz. No se abre ningún archivo, no se ejecuta ninguna migración y no se conectan configuración, documentos ni servicios.
startup.create.boundary|Missing parent folders are not created, and no settings, database, indexes, files, migration or services are opened or connected.|不会创建缺失的父文件夹，也不会打开或连接任何设置、数据库、索引、文件、迁移或服务。|不會建立缺少的父資料資料夾，也不會開啟或連線任何設定、資料庫、索引、檔案、遷移或服務。|存在しない親フォルダーは作成せず、設定、データベース、インデックス、ファイル、移行、サービスも開かず接続しません。|누락된 상위 폴더를 만들지 않으며, 설정, 데이터베이스, 인덱스, 파일, 마이그레이션 또는 서비스를 열거나 연결하지 않습니다.|No se crean las carpetas principales que faltan y no se abre ni conecta ninguna configuración, base de datos, índice, archivo, migración o servicio.
startup.create.running_title|Creating empty data folder|正在创建空数据文件夹|正在建立空的資料資料夾|空のデータフォルダーを作成中|빈 데이터 폴더를 만드는 중|Creando carpeta de datos vacía
startup.create.running_message|Creating the single empty folder and its root record…|正在创建单个空文件夹及其根记录…|正在建立單一空資料資料夾及其根記錄…|単一の空フォルダーとそのルート記録を作成しています…|단일 빈 폴더와 루트 기록을 생성하는 중…|Creando la única carpeta vacía y su registro raíz…
startup.create.cancel_requested|Cancellation requested; waiting for the creation operation to stop…|已请求取消；正在等待创建操作停止…|已要求取消；正在等待建立操作停止…|キャンセルが要求されました。作成操作の停止を待っています…|취소가 요청되었습니다. 생성 작업이 중지되기를 기다리는 중…|Se solicitó la cancelación; esperando a que se detenga la operación de creación…
startup.create.result_boundary|This result is a limited structural report only; it does not connect settings, documents or services.|此结果仅为有限的结构报告；不会连接设置、文档或服务。|此結果僅為有限的結構報告；不會連線設定、文件或服務。|この結果は限定的な構造レポートのみであり、設定、文書、サービスは接続されません。|이 결과는 제한된 구조 보고서일 뿐이며 설정, 문서 또는 서비스는 연결되지 않습니다.|Este resultado es solo un informe estructural limitado; no conecta configuración, documentos ni servicios.
startup.observe.title|Observe existing data folder (read-only)|观察现有数据文件夹（只读）|觀察現有的資料資料夾（唯讀）|既存のデータフォルダーを観察（読み取り専用）|기존 데이터 폴더 관찰(읽기 전용)|Observar la carpeta de datos existente (solo lectura)
startup.observe.running_message|Reading the existing folder record structure without creating or changing anything…|正在读取现有文件夹记录结构，不创建或更改任何内容…|正在讀取現有資料資料夾記錄結構，不建立或變更任何內容…|既存のフォルダー記録構造を、何も作成または変更せずに読み取っています…|기존 폴더 기록 구조를 아무것도 생성하거나 변경하지 않고 읽는 중…|Leyendo la estructura de registro de la carpeta existente sin crear ni cambiar nada…
startup.observe.boundary|Observation is a read-only structural report only; it grants no service permission and is not a creation receipt.|观察仅为只读结构报告；不授予任何服务权限，也不是创建回执。|觀察僅為唯讀結構報告；不授予任何服務權限，也不是建立回執。|観察は読み取り専用の構造レポートのみであり、サービスの許可を与えず、作成の受領確認でもありません。|관찰은 읽기 전용 구조 보고서일 뿐이며 서비스 권한을 부여하지 않고 생성 영수증도 아닙니다.|La observación es solo un informe estructural de solo lectura; no otorga permiso de servicio y no es un recibo de creación.
startup.kind.success|success|成功|成功|成功|성공|éxito
startup.kind.no_change|no-change|无更改|無變更|変更なし|변경 없음|sin cambios
startup.kind.already_present|already-present|已存在|已存在|既に存在|이미 존재함|ya existe
startup.kind.may_have_changed|may-have-changed|可能已更改|可能已變更|変更された可能性|변경되었을 수 있음|puede haber cambiado
startup.kind.uncertain|uncertain|不确定|不確定|不確実|불확실|incierto
startup.kind.failed|failed|失败|失敗|失敗|실패|fallido
startup.kind.stale|stale|已过期|已過期|期限切れ|만료됨|obsoleto
startup.kind.busy|busy|繁忙|忙碌|ビジー|사용 중|ocupado
startup.kind.rejected|rejected|已拒绝|已拒絕|拒否|거부됨|rechazado
startup.kind.observed|observed|已观察|已觀察|観察済み|관찰됨|observado"#;

const STARTUP_IDS: [(&str, MessageId); 27] = [
    (
        "startup.entry.create_empty",
        MessageId::StartupCreateEmptyEntry,
    ),
    (
        "startup.entry.observe_existing",
        MessageId::StartupObserveExistingEntry,
    ),
    ("startup.action.confirm", MessageId::StartupConfirm),
    ("startup.action.retry_check", MessageId::StartupRetryCheck),
    ("startup.action.cancel_check", MessageId::StartupCancelCheck),
    ("startup.create.title", MessageId::StartupCreateTitle),
    ("startup.create.note", MessageId::StartupCreateNote),
    (
        "startup.create.single_target",
        MessageId::StartupCreateSingleTarget,
    ),
    ("startup.create.impact", MessageId::StartupCreateImpact),
    ("startup.create.boundary", MessageId::StartupCreateBoundary),
    (
        "startup.create.running_title",
        MessageId::StartupCreateRunningTitle,
    ),
    (
        "startup.create.running_message",
        MessageId::StartupCreateRunningMessage,
    ),
    (
        "startup.create.cancel_requested",
        MessageId::StartupCreateCancelRequested,
    ),
    (
        "startup.create.result_boundary",
        MessageId::StartupCreateResultBoundary,
    ),
    ("startup.observe.title", MessageId::StartupObserveTitle),
    (
        "startup.observe.running_message",
        MessageId::StartupObserveRunningMessage,
    ),
    (
        "startup.observe.boundary",
        MessageId::StartupObserveBoundary,
    ),
    ("startup.kind.success", MessageId::StartupKindSuccess),
    ("startup.kind.no_change", MessageId::StartupKindNoChange),
    (
        "startup.kind.already_present",
        MessageId::StartupKindAlreadyPresent,
    ),
    (
        "startup.kind.may_have_changed",
        MessageId::StartupKindMayHaveChanged,
    ),
    ("startup.kind.uncertain", MessageId::StartupKindUncertain),
    ("startup.kind.failed", MessageId::StartupKindFailed),
    ("startup.kind.stale", MessageId::StartupKindStale),
    ("startup.kind.busy", MessageId::StartupKindBusy),
    ("startup.kind.rejected", MessageId::StartupKindRejected),
    ("startup.kind.observed", MessageId::StartupKindObserved),
];

#[test]
fn startup_panels_are_exact_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let rows: Vec<(&str, Vec<&str>)> = STARTUP_COPY
        .lines()
        .map(|line| {
            let mut parts = line.split('|');
            (parts.next().expect("key"), parts.collect())
        })
        .collect();
    assert_eq!(rows.len(), STARTUP_IDS.len());
    for (key, id) in STARTUP_IDS {
        assert_eq!(id.key(), key);
        assert!(MessageId::ALL.contains(&id));
        assert!(id.argument_names().is_empty(), "{id:?}");
        assert!(!id.critical(), "{id:?}");
        let (_, copies) = rows.iter().find(|(row_key, _)| *row_key == key).expect(key);
        assert_eq!(copies.len(), 6, "{key}");
        for (locale, expected) in locales.iter().zip(copies) {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            assert_eq!(
                resolved.render(&Message::new(id)).unwrap(),
                *expected,
                "{locale} {key}"
            );
        }
    }
    for (id, key) in [
        (MessageId::Close, "action.close"),
        (MessageId::DataLocationRetry, "data_location.action.retry"),
        (MessageId::DataLocationCancel, "data_location.action.cancel"),
    ] {
        assert_eq!(id.key(), key);
        assert!(id.argument_names().is_empty());
    }
    assert!(MessageId::Close.critical());
    assert!(!MessageId::DataLocationRetry.critical());
    assert!(!MessageId::DataLocationCancel.critical());
}

#[test]
fn tex_open_copy_is_exact_for_nine_ids_in_six_locales() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let table = "\
home.open_latex|Open LaTeX file (memory only)…|打开 LaTeX 文件（仅内存）…|開啟 LaTeX 檔案（僅記憶體）…|LaTeX ファイルを開く（メモリのみ）…|LaTeX 파일 열기(메모리 전용)…|Abrir archivo LaTeX (solo en memoria)…\n\
tex.open.pending|Waiting for a file selection…|等待选择文件…|等待選取檔案…|ファイルの選択を待っています…|파일 선택을 기다리는 중…|Esperando la selección de un archivo…\n\
tex.open.cancelled|No file was selected; no tab was added.|未选择文件；未添加标签页。|未選取檔案；未新增分頁。|ファイルが選択されなかったため、タブは追加されませんでした。|파일을 선택하지 않아 탭을 추가하지 않았습니다.|No se seleccionó ningún archivo; no se añadió ninguna pestaña.\n\
tex.open.not_tex|The selected file is not a .tex file; no tab was opened.|所选文件不是 .tex 文件；未打开标签页。|所選檔案不是 .tex 檔案；未開啟分頁。|選択したファイルは .tex ファイルではないため、タブを開きませんでした。|선택한 파일이 .tex 파일이 아니어서 탭을 열지 않았습니다.|El archivo seleccionado no es un archivo .tex; no se abrió ninguna pestaña.\n\
tex.open.too_large|The selected file exceeds the memory-only open limit; no tab was opened.|所选文件超出仅内存打开限制；未打开标签页。|所選檔案超出僅記憶體開啟限制；未開啟分頁。|選択したファイルはメモリのみの読み込み上限を超えているため、タブを開きませんでした。|선택한 파일이 메모리 전용 열기 한도를 초과하여 탭을 열지 않았습니다.|El archivo seleccionado supera el límite de apertura solo en memoria; no se abrió ninguna pestaña.\n\
tex.open.invalid_text|The selected file is not plain UTF-8 text without NUL characters; no tab was opened.|所选文件不是不含 NUL 字符的纯 UTF-8 文本；未打开标签页。|所選檔案不是不含 NUL 字元的純 UTF-8 文字；未開啟分頁。|選択したファイルは NUL 文字を含まないプレーンな UTF-8 テキストではないため、タブを開きませんでした。|선택한 파일이 NUL 문자를 포함하지 않는 일반 UTF-8 텍스트가 아니어서 탭을 열지 않았습니다.|El archivo seleccionado no es texto UTF-8 sin caracteres NUL; no se abrió ninguna pestaña.\n\
tex.open.unreadable|The selected file could not be read; no tab was opened.|无法读取所选文件；未打开标签页。|無法讀取所選檔案；未開啟分頁。|選択したファイルを読み取れなかったため、タブを開きませんでした。|선택한 파일을 읽을 수 없어 탭을 열지 않았습니다.|No se pudo leer el archivo seleccionado; no se abrió ninguna pestaña.\n\
tex.open.state_changed|The file was not opened because the window state changed; no tab was added.|窗口状态已改变，因此未打开文件；未添加标签页。|視窗狀態已改變，因此未開啟檔案；未新增分頁。|ウィンドウの状態が変わったためファイルを開かず、タブも追加しませんでした。|창 상태가 바뀌어 파일을 열지 않았고 탭도 추가하지 않았습니다.|No se abrió el archivo porque cambió el estado de la ventana; no se añadió ninguna pestaña.\n\
tex.open.exhausted|The in-memory open sequence is exhausted; no tab was opened.|内存打开序列已耗尽；未打开标签页。|記憶體開啟序列已耗盡；未開啟分頁。|メモリ内のオープン通し番号を使い切ったため、タブを開きませんでした。|메모리 열기 순번을 모두 사용하여 탭을 열지 않았습니다.|La secuencia de apertura en memoria está agotada; no se abrió ninguna pestaña.";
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
    assert_eq!(count, 9);
}

#[test]
fn missing_catalog_tex_open_ids_show_unavailable_without_becoming_critical() {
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
    for id in MessageId::ALL
        .iter()
        .copied()
        .filter(|id| *id == MessageId::HomeOpenLatex || id.key().starts_with("tex.open."))
    {
        assert!(!id.critical() && id.argument_names().is_empty(), "{id:?}");
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
    }
}
