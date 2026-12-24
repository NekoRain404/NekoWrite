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
