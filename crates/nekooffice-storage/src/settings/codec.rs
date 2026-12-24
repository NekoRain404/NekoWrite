//! Strict, bounded `settings.json` codec. Unknown fields are retained as JSON
//! values, but duplicate keys anywhere in the document are rejected rather
//! than silently taking the last one. Formatting/key order/digit spelling is
//! intentionally not preserved; only JSON semantics are.

use std::fmt;

use nekooffice_appearance::{ColorSchemeChoice, ThemeId};
use nekooffice_localization::{LanguageTag, LocalePreference};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

pub const MAX_SETTINGS_BYTES: usize = 65536;
const DUPLICATE_KEY: &str = "nko_duplicate_key";

mod fonts;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsBytesError {
    TooLarge,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SettingsBytes(Vec<u8>);

impl SettingsBytes {
    pub fn new(bytes: Vec<u8>) -> Result<Self, SettingsBytesError> {
        if bytes.len() > MAX_SETTINGS_BYTES {
            return Err(SettingsBytesError::TooLarge);
        }
        Ok(Self(bytes))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SettingsBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SettingsBytes(len={})", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsDecodeError {
    TooLarge,
    InvalidUtf8,
    InvalidJson,
    DuplicateKey,
    NotObject,
    InvalidSchema,
    UnsupportedSchema,
    InvalidColorScheme,
    InvalidThemeId,
    InvalidLocale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsEncodeError {
    TooLarge,
    Serialization,
}

impl fmt::Display for SettingsDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SettingsDecodeError {}

impl fmt::Display for SettingsEncodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SettingsEncodeError {}

#[derive(Clone, PartialEq, Eq)]
pub struct SettingsDocument {
    root: Map<String, Value>,
}

impl Default for SettingsDocument {
    fn default() -> Self {
        let mut root = Map::new();
        root.insert("schema".to_owned(), Value::Number(Number::from(1u64)));
        root.insert(
            "colorScheme".to_owned(),
            Value::String(ColorSchemeChoice::System.as_str().to_owned()),
        );
        root.insert(
            "themeId".to_owned(),
            Value::String(ThemeId::builtin().as_str().to_owned()),
        );
        Self { root }
    }
}

impl fmt::Debug for SettingsDocument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SettingsDocument(schema={}, themeId={}, colorScheme={}, locale={:?}, fields={})",
            1,
            self.theme_id().as_str(),
            self.color_scheme().as_str(),
            self.locale(),
            self.root.len()
        )
    }
}

impl SettingsDocument {
    pub fn decode(input: &[u8]) -> Result<Self, SettingsDecodeError> {
        if input.len() > MAX_SETTINGS_BYTES {
            return Err(SettingsDecodeError::TooLarge);
        }
        if input.starts_with(&[0xef, 0xbb, 0xbf]) {
            return Err(SettingsDecodeError::InvalidJson);
        }
        std::str::from_utf8(input).map_err(|_| SettingsDecodeError::InvalidUtf8)?;
        let mut deserializer = serde_json::Deserializer::from_slice(input);
        let value = NoDupValue::deserialize(&mut deserializer).map_err(|error| {
            if error.to_string().contains(DUPLICATE_KEY) {
                SettingsDecodeError::DuplicateKey
            } else {
                SettingsDecodeError::InvalidJson
            }
        })?;
        deserializer
            .end()
            .map_err(|_| SettingsDecodeError::InvalidJson)?;
        let Value::Object(root) = value.0 else {
            return Err(SettingsDecodeError::NotObject);
        };
        let schema = root
            .get("schema")
            .and_then(Value::as_u64)
            .ok_or(SettingsDecodeError::InvalidSchema)?;
        if schema == 0 {
            return Err(SettingsDecodeError::InvalidSchema);
        }
        if schema > 1 {
            return Err(SettingsDecodeError::UnsupportedSchema);
        }
        match root.get("colorScheme") {
            None => {}
            Some(Value::String(value)) => {
                if ColorSchemeChoice::from_wire(value).is_none() {
                    return Err(SettingsDecodeError::InvalidColorScheme);
                }
            }
            Some(_) => return Err(SettingsDecodeError::InvalidColorScheme),
        }
        match root.get("themeId") {
            None => {}
            Some(Value::String(value)) => {
                ThemeId::parse(value).map_err(|_| SettingsDecodeError::InvalidThemeId)?;
            }
            Some(_) => return Err(SettingsDecodeError::InvalidThemeId),
        }
        let mut root = root;
        // Encoding always writes the default explicitly. Normalize the
        // in-memory document as well so decoded and planned documents compare
        // semantically for reconciliation.
        if !root.contains_key("themeId") {
            root.insert(
                "themeId".to_owned(),
                Value::String(ThemeId::builtin().as_str().to_owned()),
            );
        }
        match root.get("locale") {
            None => {}
            Some(Value::String(value)) if value == "system" => {}
            Some(Value::String(value)) => {
                LanguageTag::parse(value).map_err(|_| SettingsDecodeError::InvalidLocale)?;
            }
            Some(_) => return Err(SettingsDecodeError::InvalidLocale),
        }
        Ok(Self { root })
    }

    pub fn encode(&self) -> Result<SettingsBytes, SettingsEncodeError> {
        let mut root = self.root.clone();
        root.insert("schema".to_owned(), Value::Number(Number::from(1u64)));
        root.insert(
            "colorScheme".to_owned(),
            Value::String(self.color_scheme().as_str().to_owned()),
        );
        root.insert(
            "themeId".to_owned(),
            Value::String(self.theme_id().as_str().to_owned()),
        );
        if let Some(locale) = root.get("locale") {
            let canonical = match locale.as_str() {
                Some("system") => "system".to_owned(),
                Some(tag) => LanguageTag::parse(tag)
                    .map_err(|_| SettingsEncodeError::Serialization)?
                    .to_string(),
                None => return Err(SettingsEncodeError::Serialization),
            };
            root.insert("locale".to_owned(), Value::String(canonical));
        }
        let bytes = serde_json::to_vec(&Value::Object(root))
            .map_err(|_| SettingsEncodeError::Serialization)?;
        SettingsBytes::new(bytes).map_err(|_| SettingsEncodeError::TooLarge)
    }

    pub fn color_scheme(&self) -> ColorSchemeChoice {
        self.root
            .get("colorScheme")
            .and_then(Value::as_str)
            .and_then(ColorSchemeChoice::from_wire)
            .unwrap_or(ColorSchemeChoice::System)
    }

    pub fn theme_id(&self) -> ThemeId {
        self.root
            .get("themeId")
            .and_then(Value::as_str)
            .and_then(|value| ThemeId::parse(value).ok())
            .unwrap_or_else(ThemeId::builtin)
    }

    pub fn with_theme_id(&self, theme_id: &ThemeId) -> Self {
        let mut root = self.root.clone();
        root.insert(
            "themeId".to_owned(),
            Value::String(theme_id.as_str().to_owned()),
        );
        Self { root }
    }

    pub fn appearance(&self) -> nekooffice_appearance::AppearancePreference {
        nekooffice_appearance::AppearancePreference {
            theme_id: self.theme_id(),
            color_scheme: self.color_scheme(),
        }
    }

    pub fn with_appearance(
        &self,
        preference: &nekooffice_appearance::AppearancePreference,
    ) -> Self {
        self.with_color_scheme(preference.color_scheme)
            .with_theme_id(&preference.theme_id)
    }

    pub fn with_color_scheme(&self, choice: ColorSchemeChoice) -> Self {
        let mut root = self.root.clone();
        root.insert(
            "colorScheme".to_owned(),
            Value::String(choice.as_str().to_owned()),
        );
        Self { root }
    }

    pub fn locale(&self) -> LocalePreference {
        match self.root.get("locale").and_then(Value::as_str) {
            None | Some("system") => LocalePreference::System,
            Some(tag) => LanguageTag::parse(tag)
                .map(LocalePreference::Explicit)
                .unwrap_or(LocalePreference::System),
        }
    }

    pub fn with_locale(&self, preference: LocalePreference) -> Self {
        let mut root = self.root.clone();
        match preference {
            LocalePreference::System => {
                root.remove("locale");
            }
            LocalePreference::Explicit(tag) => {
                root.insert("locale".to_owned(), Value::String(tag.to_string()));
            }
        }
        Self { root }
    }

    pub fn with_locale_tag(&self, tag: &str) -> Option<Self> {
        LanguageTag::parse(tag)
            .ok()
            .map(|tag| self.with_locale(LocalePreference::Explicit(tag)))
    }
}

struct NoDupValue(Value);

impl<'de> Deserialize<'de> for NoDupValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NoDupVisitor)
    }
}

struct NoDupVisitor;

impl<'de> Visitor<'de> for NoDupVisitor {
    type Value = NoDupValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value without duplicate object keys")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::Bool(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::Number(Number::from(value))))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::Number(Number::from(value))))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Number::from_f64(value)
            .map(|number| NoDupValue(Value::Number(number)))
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::String(value.to_owned())))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::String(value)))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::Null))
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(NoDupValue(Value::Null))
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        NoDupValue::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = access.next_element::<NoDupValue>()? {
            values.push(value.0);
        }
        Ok(NoDupValue(Value::Array(values)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
        let mut map = Map::new();
        while let Some(key) = access.next_key::<String>()? {
            if map.contains_key(&key) {
                return Err(de::Error::custom(DUPLICATE_KEY));
            }
            let value = access.next_value::<NoDupValue>()?.0;
            map.insert(key, value);
        }
        Ok(NoDupValue(Value::Object(map)))
    }
}
