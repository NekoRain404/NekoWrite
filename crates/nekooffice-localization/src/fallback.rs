//! Explicit fallback data and catalog-set resolution. Chinese never drops a
//! script or region by truncating subtags; non-zh base fallback is allowed
//! only when the built-in set has one catalog for that language.

use std::collections::BTreeMap;
use std::fmt;

use crate::catalog::{Catalog, CatalogError, RenderError};
use crate::language_tag::LanguageTag;
use crate::message::{Message, MessageId};

pub(crate) fn explicit_parent(canonical: &str) -> Option<&'static str> {
    match canonical {
        "en-US" | "en-GB" => Some("en"),
        "es-ES" | "es-419" | "es-MX" | "es-AR" => Some("es"),
        "ja-JP" => Some("ja"),
        "ko-KR" => Some("ko"),
        "zh-Hans" | "zh-Hans-CN" | "zh-Hans-SG" => Some("zh-CN"),
        "zh-Hant" | "zh-Hant-TW" | "zh-Hant-HK" | "zh-Hant-MO" | "zh-HK" | "zh-MO" => Some("zh-TW"),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagnostic {
    UnsupportedLocale {
        requested: LanguageTag,
        fallback: LanguageTag,
    },
    MappedLocale {
        requested: LanguageTag,
        resolved: LanguageTag,
    },
    MissingMessage {
        locale: LanguageTag,
        id: MessageId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveError {
    NoCandidates,
    UnusableEnglishCatalog,
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ResolveError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogSet {
    catalogs: BTreeMap<LanguageTag, Catalog>,
}

impl CatalogSet {
    pub fn from_catalogs(catalogs: Vec<Catalog>) -> Result<Self, CatalogError> {
        let mut map = BTreeMap::new();
        for catalog in catalogs {
            let locale = catalog.locale().clone();
            if map.insert(locale.clone(), catalog).is_some() {
                return Err(CatalogError::DuplicateLocale(locale));
            }
        }
        Ok(Self { catalogs: map })
    }

    pub fn locales(&self) -> impl Iterator<Item = &LanguageTag> {
        self.catalogs.keys()
    }

    pub fn exact(&self, tag: &LanguageTag) -> Option<&Catalog> {
        self.catalogs.get(tag)
    }

    pub fn resolve_system_candidates(
        &self,
        candidates: &[LanguageTag],
    ) -> Result<ResolvedCatalog, ResolveError> {
        if candidates.is_empty() {
            return Err(ResolveError::NoCandidates);
        }
        let mut first_unknown = None;
        for candidate in candidates {
            if self.supported_target(candidate).is_some() {
                return self.resolve(candidate);
            }
            if first_unknown.is_none() {
                first_unknown = Some(candidate.clone());
            }
        }
        self.resolve(first_unknown.as_ref().expect("candidates nonempty"))
    }

    pub fn resolve(&self, requested: &LanguageTag) -> Result<ResolvedCatalog, ResolveError> {
        let en = LanguageTag::parse("en").map_err(|_| ResolveError::UnusableEnglishCatalog)?;
        let (resolved_tag, mut diagnostics) = match self.supported_target(requested) {
            Some(target) => {
                let mut diagnostics = Vec::new();
                if &target != requested {
                    diagnostics.push(Diagnostic::MappedLocale {
                        requested: requested.clone(),
                        resolved: target.clone(),
                    });
                }
                (target, diagnostics)
            }
            None => {
                let fallback = en.clone();
                (
                    requested.clone(),
                    vec![Diagnostic::UnsupportedLocale {
                        requested: requested.clone(),
                        fallback,
                    }],
                )
            }
        };
        let primary = self
            .catalogs
            .get(&resolved_tag)
            .or_else(|| self.catalogs.get(&en))
            .ok_or(ResolveError::UnusableEnglishCatalog)?;
        let mut chain = vec![primary.clone()];
        if let Some(english) = self.catalogs.get(&en)
            && english.locale() != primary.locale()
        {
            chain.push(english.clone());
        }
        let resolved = ResolvedCatalog {
            resolved_tag,
            chain,
            diagnostics: Vec::new(),
        };
        for catalog in &resolved.chain {
            for id in MessageId::ALL {
                if !catalog.contains(*id) {
                    diagnostics.push(Diagnostic::MissingMessage {
                        locale: catalog.locale().clone(),
                        id: *id,
                    });
                }
            }
        }
        diagnostics.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        Ok(ResolvedCatalog {
            resolved_tag: resolved.resolved_tag,
            chain: resolved.chain,
            diagnostics,
        })
    }

    fn supported_target(&self, requested: &LanguageTag) -> Option<LanguageTag> {
        if self.catalogs.contains_key(requested) {
            return Some(requested.clone());
        }
        let canonical = requested.as_str();
        let explicit = explicit_parent(canonical);
        if let Some(target) = explicit {
            return LanguageTag::parse(target).ok();
        }
        let language = requested.language();
        if language == "zh" {
            return None;
        }
        let mut matches = self
            .catalogs
            .keys()
            .filter(|tag| tag.language() == language);
        let first = matches.next()?.clone();
        matches.next().is_none().then_some(first)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedCatalog {
    resolved_tag: LanguageTag,
    chain: Vec<Catalog>,
    diagnostics: Vec<Diagnostic>,
}

impl ResolvedCatalog {
    pub fn resolved_tag(&self) -> &LanguageTag {
        &self.resolved_tag
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn render(&self, message: &Message) -> Result<String, RenderError> {
        for catalog in &self.chain {
            if let Some(text) = catalog.render(message)? {
                return Ok(text);
            }
        }
        if message.id.critical() {
            Err(RenderError::MissingCritical(message.id))
        } else {
            Ok("[unavailable]".to_owned())
        }
    }
}
