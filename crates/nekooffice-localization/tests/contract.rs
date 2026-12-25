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
