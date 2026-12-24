use std::collections::BTreeMap;
use std::ffi::OsString;

use nekooffice_platform::LinuxSystemLocalePort;
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocaleEnv, SystemLocalePort, SystemLocaleRead,
    parse_system_locale,
};

fn env(pairs: &[(&str, &str)]) -> SystemLocaleEnv {
    let mut map = BTreeMap::new();
    for (key, value) in pairs {
        map.insert((*key).to_owned(), OsString::from(*value));
    }
    SystemLocaleEnv::from_map(map)
}

fn tags(read: SystemLocaleRead) -> Vec<String> {
    match read {
        SystemLocaleRead::Candidates(tags) => tags.into_iter().map(|t| t.to_string()).collect(),
        other => panic!("expected candidates, got {other:?}"),
    }
}

#[test]
fn precedence_and_c_posix_ignore_language() {
    assert_eq!(
        parse_system_locale(
            &env(&[("LC_ALL", "C"), ("LANGUAGE", "zh_CN")]),
            &SettingsCancelFlag::new()
        ),
        SystemLocaleRead::NoPreference
    );
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LC_MESSAGES", "ja_JP.UTF-8"), ("LANG", "ko_KR.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["ja-JP"]
    );
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LC_ALL", ""), ("LANG", "es_ES.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["es-ES"]
    );
}

#[test]
fn language_list_is_filtered_and_deduplicated() {
    assert_eq!(
        tags(parse_system_locale(
            &env(&[
                ("LANGUAGE", "de_DE:zh_CN::bad tag"),
                ("LANG", "en_US.UTF-8")
            ]),
            &SettingsCancelFlag::new()
        )),
        ["de-DE", "zh-CN", "en-US"]
    );
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LANGUAGE", "zh_CN:zh_CN"), ("LANG", "zh_CN.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["zh-CN"]
    );
}

#[test]
fn missing_or_unusable_sources_fail_closed() {
    assert_eq!(
        parse_system_locale(&env(&[]), &SettingsCancelFlag::new()),
        SystemLocaleRead::Unavailable
    );
    assert_eq!(
        parse_system_locale(&env(&[("LANGUAGE", "zh_CN")]), &SettingsCancelFlag::new()),
        SystemLocaleRead::Unavailable
    );
    assert_eq!(
        parse_system_locale(
            &env(&[("LANG", "not a locale")]),
            &SettingsCancelFlag::new()
        ),
        SystemLocaleRead::Unavailable
    );
}

#[test]
fn cancelled_never_reports_candidates() {
    let cancel = SettingsCancelFlag::new();
    cancel.cancel();
    assert_eq!(
        parse_system_locale(&env(&[("LANG", "zh_CN.UTF-8")]), &cancel),
        SystemLocaleRead::Cancelled
    );
}

#[test]
fn linux_adapter_is_manual_only() {
    let port = LinuxSystemLocalePort::new();
    assert_eq!(
        port.refresh_capability(),
        LocaleRefreshCapability::ManualOnly
    );
    let read = port.read(&SettingsCancelFlag::new());
    assert!(matches!(
        read,
        SystemLocaleRead::Candidates(_)
            | SystemLocaleRead::NoPreference
            | SystemLocaleRead::Unavailable
    ));
}

#[test]
fn typical_linux_locale_identifiers_normalize_to_canonical_tags() {
    for (raw, expected) in [
        ("en_US.UTF-8", "en-US"),
        ("es_ES.UTF-8", "es-ES"),
        ("ja_JP.UTF-8", "ja-JP"),
        ("ko_KR.UTF-8", "ko-KR"),
        ("zh_CN.UTF-8", "zh-CN"),
        ("zh_TW.UTF-8", "zh-TW"),
        ("zh_HK.UTF-8", "zh-HK"),
        ("zh_Hant_HK.UTF-8", "zh-Hant-HK"),
        ("ZH_cn.UTF-8@modifier", "zh-CN"),
    ] {
        assert_eq!(
            tags(parse_system_locale(
                &env(&[("LANG", raw)]),
                &SettingsCancelFlag::new()
            )),
            [expected],
            "{raw}"
        );
    }
}

#[test]
fn language_preference_list_keeps_order_for_catalog_resolution() {
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LANGUAGE", "de_DE:zh_CN"), ("LANG", "en_US.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["de-DE", "zh-CN", "en-US"]
    );
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LANGUAGE", "zh_CN:en"), ("LANG", "en_US.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["zh-CN", "en", "en-US"]
    );
    assert_eq!(
        tags(parse_system_locale(
            &env(&[("LANGUAGE", "de:fr"), ("LANG", "en_US.UTF-8")]),
            &SettingsCancelFlag::new()
        )),
        ["de", "fr", "en-US"]
    );
}
