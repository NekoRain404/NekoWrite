//! Strict parser for built-in and future data-only theme catalogs. No CSS,
//! scripts or paths are accepted; every token value is a literal color.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

use crate::preference::ThemeId;
use crate::snapshot::EffectiveScheme;
use crate::tokens::{Rgb, TokenId, base_tokens};

const BUILTIN_CATALOG: &str = include_str!("../resources/builtin-themes.json");
const DUPLICATE_KEY: &str = "nko_theme_duplicate_key";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogError {
    InvalidUtf8,
    InvalidJson,
    DuplicateKey,
    NotObject,
    MissingField,
    UnknownField,
    UnsupportedSchema,
    InvalidVersion,
    UnsupportedVersion,
    InvalidThemeId,
    DuplicateThemeId,
    InvalidToken,
    InvalidColor,
    MissingVariant,
    WrongType,
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidUtf8 => "theme catalog is not UTF-8",
            Self::InvalidJson => "theme catalog is not valid JSON",
            Self::DuplicateKey => "theme catalog contains a duplicate key",
            Self::NotObject => "theme catalog root is not an object",
            Self::MissingField => "theme catalog is missing a required field",
            Self::UnknownField => "theme catalog contains an unknown field",
            Self::UnsupportedSchema => "theme catalog schema is unsupported",
            Self::InvalidVersion => "theme version is zero or invalid",
            Self::UnsupportedVersion => "theme version is not supported",
            Self::InvalidThemeId => "theme id is not ASCII [a-z0-9][a-z0-9-]{0,63}",
            Self::DuplicateThemeId => "theme id is duplicated",
            Self::InvalidToken => "theme contains an unknown token name",
            Self::InvalidColor => "theme token is not lowercase #rrggbb",
            Self::MissingVariant => "theme is missing a light or dark variant",
            Self::WrongType => "theme field has the wrong JSON type",
        })
    }
}

impl std::error::Error for CatalogError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeVariant {
    values: BTreeMap<TokenId, Rgb>,
}

impl ThemeVariant {
    pub fn tokens(&self) -> &BTreeMap<TokenId, Rgb> {
        &self.values
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeDefinition {
    id: ThemeId,
    version: u64,
    light: ThemeVariant,
    dark: ThemeVariant,
}

impl ThemeDefinition {
    pub fn id(&self) -> &ThemeId {
        &self.id
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn variant(&self, scheme: EffectiveScheme) -> &ThemeVariant {
        match scheme {
            EffectiveScheme::Light => &self.light,
            EffectiveScheme::Dark => &self.dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeCatalog {
    schema_version: u32,
    themes: BTreeMap<ThemeId, ThemeDefinition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Resolution {
    pub(crate) theme_id: ThemeId,
    pub(crate) tokens: BTreeMap<TokenId, Rgb>,
    pub(crate) missing_tokens: BTreeSet<TokenId>,
    pub(crate) theme_unavailable: bool,
    pub(crate) builtin_unavailable: bool,
}

impl ThemeCatalog {
    pub fn builtin() -> Result<Self, CatalogError> {
        Self::parse(BUILTIN_CATALOG.as_bytes())
    }

    /// Independent fallback catalog used only if embedded packaging validation
    /// fails at startup. Resolution still falls back to immutable base tokens.
    pub fn empty() -> Self {
        Self {
            schema_version: 1,
            themes: BTreeMap::new(),
        }
    }

    pub fn parse(input: &[u8]) -> Result<Self, CatalogError> {
        std::str::from_utf8(input).map_err(|_| CatalogError::InvalidUtf8)?;
        let mut deserializer = serde_json::Deserializer::from_slice(input);
        let value = NoDupValue::deserialize(&mut deserializer).map_err(|error| {
            if error.to_string().contains(DUPLICATE_KEY) {
                CatalogError::DuplicateKey
            } else {
                CatalogError::InvalidJson
            }
        })?;
        deserializer.end().map_err(|_| CatalogError::InvalidJson)?;
        let Value::Object(root) = value.0 else {
            return Err(CatalogError::NotObject);
        };
        reject_unknown(&root, &["schemaVersion", "themes"])?;
        let schema_version = root
            .get("schemaVersion")
            .ok_or(CatalogError::MissingField)?
            .as_u64()
            .ok_or(CatalogError::WrongType)?;
        if schema_version != 1 {
            return Err(CatalogError::UnsupportedSchema);
        }
        let schema_version =
            u32::try_from(schema_version).map_err(|_| CatalogError::UnsupportedSchema)?;
        let themes_value = root
            .get("themes")
            .ok_or(CatalogError::MissingField)?
            .as_array()
            .ok_or(CatalogError::WrongType)?;
        let mut themes = BTreeMap::new();
        for theme_value in themes_value {
            let theme = parse_theme(theme_value)?;
            if themes.insert(theme.id.clone(), theme).is_some() {
                return Err(CatalogError::DuplicateThemeId);
            }
        }
        Ok(Self {
            schema_version,
            themes,
        })
    }

    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    pub fn contains(&self, id: &ThemeId) -> bool {
        self.themes.contains_key(id)
    }

    pub fn theme(&self, id: &ThemeId) -> Option<&ThemeDefinition> {
        self.themes.get(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &ThemeId> {
        self.themes.keys()
    }

    pub(crate) fn resolve(&self, requested: &ThemeId, scheme: EffectiveScheme) -> Resolution {
        let builtin = ThemeId::builtin();
        let requested_theme = self.themes.get(requested);
        let builtin_theme = self.themes.get(&builtin);
        let selected = requested_theme.or(builtin_theme);
        let theme_unavailable = requested != &builtin && requested_theme.is_none();
        let builtin_unavailable =
            (requested == &builtin || requested_theme.is_none()) && builtin_theme.is_none();
        let base = base_tokens(scheme);
        let mut tokens = BTreeMap::new();
        let mut missing_tokens = BTreeSet::new();
        for token in TokenId::ALL {
            match selected.and_then(|theme| theme.variant(scheme).values.get(&token)) {
                Some(value) => {
                    tokens.insert(token, *value);
                }
                None => {
                    tokens.insert(token, base[&token]);
                    missing_tokens.insert(token);
                }
            }
        }
        let resolved_theme_id = selected.map(|theme| theme.id.clone()).unwrap_or(builtin);
        Resolution {
            theme_id: resolved_theme_id,
            tokens,
            missing_tokens,
            theme_unavailable,
            builtin_unavailable,
        }
    }
}

fn parse_theme(value: &Value) -> Result<ThemeDefinition, CatalogError> {
    let object = value.as_object().ok_or(CatalogError::WrongType)?;
    reject_unknown(object, &["id", "version", "variants"])?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .ok_or(CatalogError::WrongType)?;
    let id = ThemeId::parse(id).map_err(|_| CatalogError::InvalidThemeId)?;
    let version = object
        .get("version")
        .and_then(Value::as_u64)
        .ok_or(CatalogError::WrongType)?;
    if version == 0 {
        return Err(CatalogError::InvalidVersion);
    }
    if version != 1 {
        return Err(CatalogError::UnsupportedVersion);
    }
    let variants = object
        .get("variants")
        .and_then(Value::as_object)
        .ok_or(CatalogError::WrongType)?;
    reject_unknown(variants, &["light", "dark"])?;
    let light = variants
        .get("light")
        .ok_or(CatalogError::MissingVariant)
        .and_then(parse_variant)?;
    let dark = variants
        .get("dark")
        .ok_or(CatalogError::MissingVariant)
        .and_then(parse_variant)?;
    Ok(ThemeDefinition {
        id,
        version,
        light,
        dark,
    })
}

fn parse_variant(value: &Value) -> Result<ThemeVariant, CatalogError> {
    let object = value.as_object().ok_or(CatalogError::WrongType)?;
    let mut values = BTreeMap::new();
    for (key, value) in object {
        let token = TokenId::parse(key).ok_or(CatalogError::InvalidToken)?;
        let literal = value.as_str().ok_or(CatalogError::InvalidColor)?;
        let rgb = Rgb::parse_lower_hex(literal).ok_or(CatalogError::InvalidColor)?;
        values.insert(token, rgb);
    }
    Ok(ThemeVariant { values })
}

fn reject_unknown(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), CatalogError> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(CatalogError::UnknownField);
        }
    }
    Ok(())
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
        formatter.write_str("JSON without duplicate object keys")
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
