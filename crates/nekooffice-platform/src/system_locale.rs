//! OS-neutral system interface-language input. This slice exposes only an
//! explicit read; there is intentionally no notification subscription port.

use std::collections::BTreeMap;
use std::ffi::OsString;

use nekooffice_localization::LanguageTag;
use nekooffice_storage::settings::SettingsCancelFlag;

const MAX_CANDIDATES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemLocaleRead {
    Candidates(Vec<LanguageTag>),
    NoPreference,
    Unavailable,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleRefreshCapability {
    ManualOnly,
}

pub trait SystemLocalePort: Send + Sync {
    fn read(&self, cancel: &SettingsCancelFlag) -> SystemLocaleRead;

    fn refresh_capability(&self) -> LocaleRefreshCapability;
}

#[derive(Clone, Debug, Default)]
pub struct SystemLocaleEnv {
    lc_all: Option<OsString>,
    lc_messages: Option<OsString>,
    lang: Option<OsString>,
    language: Option<OsString>,
}

impl SystemLocaleEnv {
    pub fn from_map(mut map: BTreeMap<String, OsString>) -> Self {
        Self {
            lc_all: map.remove("LC_ALL"),
            lc_messages: map.remove("LC_MESSAGES"),
            lang: map.remove("LANG"),
            language: map.remove("LANGUAGE"),
        }
    }

    pub fn from_lookup(mut lookup: impl FnMut(&str) -> Option<OsString>) -> Self {
        Self {
            lc_all: lookup("LC_ALL"),
            lc_messages: lookup("LC_MESSAGES"),
            lang: lookup("LANG"),
            language: lookup("LANGUAGE"),
        }
    }

    fn effective(&self) -> Option<&str> {
        [&self.lc_all, &self.lc_messages, &self.lang]
            .into_iter()
            .filter_map(|value| value.as_ref())
            .filter(|value| !value.is_empty())
            .find_map(|value| value.to_str())
    }
}

/// Parse a POSIX-style user language preference without consulting process
/// globals. Candidate order is preserved and bounded; resolution against the
/// catalog set happens in the localization layer.
pub fn parse_system_locale(env: &SystemLocaleEnv, cancel: &SettingsCancelFlag) -> SystemLocaleRead {
    if cancel.is_cancelled() {
        return SystemLocaleRead::Cancelled;
    }
    let Some(effective) = env.effective() else {
        return SystemLocaleRead::Unavailable;
    };
    if is_c_locale(effective) {
        return SystemLocaleRead::NoPreference;
    }
    let mut candidates = Vec::new();
    if let Some(language) = env.language.as_ref().and_then(|value| value.to_str()) {
        for item in language.split(':') {
            if item.is_empty() {
                continue;
            }
            push_normalized(&mut candidates, item);
            if candidates.len() == MAX_CANDIDATES {
                break;
            }
        }
    }
    if candidates.len() < MAX_CANDIDATES {
        push_normalized(&mut candidates, effective);
    }
    if cancel.is_cancelled() {
        return SystemLocaleRead::Cancelled;
    }
    if candidates.is_empty() {
        SystemLocaleRead::Unavailable
    } else {
        SystemLocaleRead::Candidates(candidates)
    }
}

fn is_c_locale(value: &str) -> bool {
    let without_modifier = value.split('@').next().unwrap_or_default();
    let without_encoding = without_modifier.split('.').next().unwrap_or_default();
    without_encoding.eq_ignore_ascii_case("C") || without_encoding.eq_ignore_ascii_case("POSIX")
}

fn push_normalized(candidates: &mut Vec<LanguageTag>, raw: &str) {
    let without_modifier = raw.split('@').next().unwrap_or_default();
    let without_encoding = without_modifier.split('.').next().unwrap_or_default();
    let Ok(tag) = LanguageTag::parse(without_encoding) else {
        return;
    };
    if !candidates.contains(&tag) {
        candidates.push(tag);
    }
}
