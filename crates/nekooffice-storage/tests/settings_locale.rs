use nekooffice_localization::{LanguageTag, LocalePreference};
use nekooffice_storage::settings::{SettingsDecodeError, SettingsDocument};

fn fr() -> LocalePreference {
    LocalePreference::Explicit(LanguageTag::parse("fr").unwrap())
}

#[test]
fn missing_or_system_locale_means_system_without_adding_a_field() {
    for input in [
        br#"{"schema":1}"#.as_slice(),
        br#"{"schema":1,"locale":"system"}"#,
    ] {
        let doc = SettingsDocument::decode(input).expect("decode");
        assert_eq!(doc.locale(), LocalePreference::System);
    }
    let doc = SettingsDocument::decode(br#"{"schema":1}"#).unwrap();
    let encoded = doc
        .with_color_scheme(nekooffice_storage::settings::ColorSchemeChoice::Dark)
        .encode()
        .unwrap();
    assert!(
        !String::from_utf8(encoded.into_bytes())
            .unwrap()
            .contains("locale")
    );
}

#[test]
fn explicit_locale_is_canonical_and_round_trips_with_colour() {
    let doc = SettingsDocument::default()
        .with_color_scheme(nekooffice_storage::settings::ColorSchemeChoice::Light)
        .with_locale_tag("zh_hans_cn")
        .expect("tag");
    let bytes = doc.encode().unwrap();
    assert!(
        String::from_utf8(bytes.as_bytes().to_vec())
            .unwrap()
            .contains("zh-Hans-CN")
    );
    let decoded = SettingsDocument::decode(bytes.as_bytes()).unwrap();
    assert_eq!(
        decoded.locale(),
        LocalePreference::Explicit(LanguageTag::parse("zh-Hans-CN").unwrap())
    );
    assert_eq!(
        decoded.color_scheme(),
        nekooffice_storage::settings::ColorSchemeChoice::Light
    );
}

#[test]
fn valid_unknown_locale_is_preserved_but_malformed_values_fail_closed() {
    let doc = SettingsDocument::decode(br#"{"schema":1,"locale":"fr"}"#).unwrap();
    assert_eq!(doc.locale(), fr());
    assert_eq!(
        doc.encode().unwrap().as_bytes(),
        br##"{"colorScheme":"system","locale":"fr","schema":1,"themeId":"builtin"}"##
    );
    for bad in [
        br#"{"schema":1,"colorScheme":"dark","locale":1}"#.as_slice(),
        br#"{"schema":1,"colorScheme":"dark","locale":" has space"}"#.as_slice(),
        br#"{"schema":1,"colorScheme":"dark","locale":"zh--CN"}"#.as_slice(),
        br#"{"schema":1,"colorScheme":"dark","locale":"toolonglanguage"}"#.as_slice(),
    ] {
        assert_eq!(
            SettingsDocument::decode(bad),
            Err(SettingsDecodeError::InvalidLocale),
            "{bad:?}"
        );
    }
}

#[test]
fn duplicate_keys_win_before_locale_validation() {
    let input = br#"{"schema":1,"locale":"bad tag","locale":"fr"}"#;
    assert_eq!(
        SettingsDocument::decode(input),
        Err(SettingsDecodeError::DuplicateKey)
    );
}

#[test]
fn system_selection_removes_locale_but_preserves_unknown_fields() {
    let input = br#"{"schema":1,"locale":"fr","unknown":{"nested":true}}"#;
    let doc = SettingsDocument::decode(input).unwrap();
    let system = doc.with_locale(LocalePreference::System);
    assert_eq!(system.locale(), LocalePreference::System);
    let encoded = system.encode().unwrap();
    let text = String::from_utf8(encoded.as_bytes().to_vec()).unwrap();
    assert!(!text.contains("\"locale\""));
    assert!(text.contains("\"unknown\":{\"nested\":true}"));
}
