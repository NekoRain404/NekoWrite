use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};

fn resolve(tag: &str) -> String {
    let set = builtin_catalogs().unwrap();
    set.resolve_system_candidates(&[LanguageTag::parse(tag).unwrap()])
        .unwrap()
        .render(&Message::new(MessageId::LanguageTitle))
        .unwrap()
}

#[test]
fn exact_and_explicit_parent_mapping_are_frozen() {
    for (tag, title) in [
        ("en-US", "Language"),
        ("en-GB", "Language"),
        ("es-ES", "Idioma"),
        ("es-419", "Idioma"),
        ("es-MX", "Idioma"),
        ("es-AR", "Idioma"),
        ("ja-JP", "言語"),
        ("ko-KR", "언어"),
        ("zh-CN", "语言"),
        ("zh-TW", "語言"),
        ("zh-HK", "語言"),
        ("zh_Hant-HK", "語言"),
        ("zh-Hant", "語言"),
        ("zh-Hant-TW", "語言"),
        ("zh-Hant-MO", "語言"),
        ("zh-Hans", "语言"),
        ("zh-Hans-CN", "语言"),
        ("zh-Hans-SG", "语言"),
    ] {
        assert_eq!(resolve(tag), title, "{tag}");
    }
}

#[test]
fn explicit_parents_are_not_subtag_truncation() {
    let set = builtin_catalogs().unwrap();
    let pick = |tag: &str| {
        let tag = LanguageTag::parse(tag).unwrap();
        let resolved = set.resolve_system_candidates(&[tag]).unwrap();
        resolved.resolved_tag().as_str().to_owned()
    };
    assert_eq!(pick("zh"), "zh");
    assert_eq!(pick("zh-Hans"), "zh-CN");
    assert_eq!(pick("fr"), "fr");
    assert_eq!(resolve("zh"), "Language");
    assert_eq!(resolve("zh-Hans"), "语言");
    assert_eq!(resolve("fr"), "Language");
}

#[test]
fn candidate_order_skips_unsupported_and_keeps_first_unknown_fallback() {
    let set = builtin_catalogs().unwrap();
    let pick = |tags: &[&str]| {
        let tags: Vec<_> = tags
            .iter()
            .map(|tag| LanguageTag::parse(tag).unwrap())
            .collect();
        set.resolve_system_candidates(&tags)
            .unwrap()
            .resolved_tag()
            .as_str()
            .to_owned()
    };
    assert_eq!(pick(&["de-DE", "zh-CN"]), "zh-CN");
    assert_eq!(pick(&["zh-CN", "en"]), "zh-CN");
    assert_eq!(pick(&["de", "fr"]), "de");
    assert_eq!(pick(&["en-US"]), "en");
    assert_eq!(pick(&["zh-Hant-HK"]), "zh-TW");
}

#[test]
fn missing_key_fallback_is_per_key_and_script_safe() {
    let set = builtin_catalogs().unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("zh-CN").unwrap()])
        .unwrap();
    let message = Message::with_text(MessageId::LanguageUnknownOption, "tag", "fr");
    assert_eq!(resolved.render(&message).unwrap(), "其他：fr（英文回退）");
}

#[test]
fn language_tags_reject_duplicate_or_out_of_order_variants() {
    use nekooffice_localization::LanguageTag;
    assert!(LanguageTag::parse("de-CH-1901").is_ok());
    assert!(LanguageTag::parse("de-CH-1901-1996").is_ok());
    assert!(LanguageTag::parse("de-CH-1901-1901").is_err());
    assert!(LanguageTag::parse("de-1901-CH").is_err());
    assert!(LanguageTag::parse("de-1901-Latn").is_err());
    assert!(LanguageTag::parse("de-CH-US").is_err());
    assert!(LanguageTag::parse("de-Latn-CH-1901").is_ok());
}
