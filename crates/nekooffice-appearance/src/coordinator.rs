//! Pure appearance state machine: preferences, OS observations and monotonic
//! snapshot publication. IO and scheduling are deliberately absent.

use std::collections::BTreeSet;
use std::fmt;

use crate::catalog::ThemeCatalog;
use crate::preference::{
    AppearancePreference, ColorSchemeChoice, Observed, SystemColor, SystemMotion, ThemeId,
};
use crate::snapshot::{EffectiveScheme, MotionDecision, Notice, ThemeGeneration, ThemeSnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeError {
    UnknownTheme,
    GenerationExhausted,
}

impl fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownTheme => "theme is not present in the validated catalog",
            Self::GenerationExhausted => "theme generation is exhausted",
        })
    }
}

impl std::error::Error for ThemeError {}

#[derive(Clone, Debug)]
pub struct ThemeCoordinator {
    catalog: ThemeCatalog,
    requested: AppearancePreference,
    last_system_scheme: Option<EffectiveScheme>,
    motion_source: Observed<SystemMotion>,
    motion_unknown_notice: bool,
    color_unknown_notice: Option<Notice>,
    subscription_unavailable: bool,
    snapshot: ThemeSnapshot,
}

impl ThemeCoordinator {
    pub fn new(catalog: ThemeCatalog) -> Self {
        Self::with_generation_seed(catalog, ThemeGeneration::initial())
    }

    pub fn with_generation_seed(catalog: ThemeCatalog, seed: ThemeGeneration) -> Self {
        let mut coordinator = Self {
            catalog,
            requested: AppearancePreference::default(),
            last_system_scheme: None,
            motion_source: Observed::Unknown,
            motion_unknown_notice: false,
            color_unknown_notice: None,
            subscription_unavailable: false,
            snapshot: ThemeSnapshot {
                generation: seed,
                requested: AppearancePreference::default(),
                resolved_theme_id: ThemeId::builtin(),
                effective_scheme: EffectiveScheme::Light,
                motion: MotionDecision::Reduce,
                motion_source: Observed::Unknown,
                tokens: crate::tokens::base_tokens(EffectiveScheme::Light),
                notices: BTreeSet::new(),
            },
        };
        coordinator.snapshot = coordinator.candidate(seed);
        coordinator
    }

    pub fn snapshot(&self) -> &ThemeSnapshot {
        &self.snapshot
    }

    pub fn preference(&self) -> &AppearancePreference {
        &self.requested
    }

    pub fn catalog(&self) -> &ThemeCatalog {
        &self.catalog
    }

    pub fn select_color(&mut self, choice: ColorSchemeChoice) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        next.requested.color_scheme = choice;
        self.publish(next)
    }

    pub fn select_theme(&mut self, theme_id: ThemeId) -> Result<bool, ThemeError> {
        if !self.catalog.contains(&theme_id) {
            return Err(ThemeError::UnknownTheme);
        }
        let mut next = self.clone();
        next.requested.theme_id = theme_id;
        self.publish(next)
    }

    /// Persisted values may name a theme absent from this build; preserve the
    /// requested id and resolve through fallback instead of rewriting it.
    pub fn adopt_persisted(
        &mut self,
        preference: AppearancePreference,
    ) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        next.requested = preference;
        self.publish(next)
    }

    pub fn adopt_persisted_fields(
        &mut self,
        theme_id: Option<ThemeId>,
        color_scheme: Option<ColorSchemeChoice>,
    ) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        if let Some(theme_id) = theme_id {
            next.requested.theme_id = theme_id;
        }
        if let Some(color_scheme) = color_scheme {
            next.requested.color_scheme = color_scheme;
        }
        self.publish(next)
    }

    pub fn reset_to_default(&mut self) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        next.requested = AppearancePreference::default();
        self.publish(next)
    }

    /// `Unknown` color keeps the last usable scheme (or Light initially), while
    /// unknown motion always computes Reduce regardless of the previous allow.
    pub fn apply_system_read(
        &mut self,
        color: Observed<SystemColor>,
        motion: Observed<SystemMotion>,
    ) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        match color {
            Observed::Known(SystemColor::Light | SystemColor::NoPreference) => {
                next.last_system_scheme = Some(EffectiveScheme::Light);
                next.color_unknown_notice = None;
            }
            Observed::Known(SystemColor::Dark) => {
                next.last_system_scheme = Some(EffectiveScheme::Dark);
                next.color_unknown_notice = None;
            }
            Observed::Unknown => {
                next.color_unknown_notice = Some(if next.last_system_scheme.is_some() {
                    Notice::SystemColorUnknownKeepingLast
                } else {
                    Notice::SystemColorUnknownInitial
                });
            }
        }
        match motion {
            Observed::Known(value) => {
                next.motion_source = Observed::Known(value);
                next.motion_unknown_notice = false;
            }
            Observed::Unknown => {
                next.motion_source = Observed::Unknown;
                next.motion_unknown_notice = true;
            }
        }
        self.publish(next)
    }

    pub fn set_subscription_available(&mut self, available: bool) -> Result<bool, ThemeError> {
        let mut next = self.clone();
        next.subscription_unavailable = !available;
        self.publish(next)
    }

    fn publish(&mut self, mut next: Self) -> Result<bool, ThemeError> {
        let candidate = next.candidate(self.snapshot.generation);
        if candidate == self.snapshot {
            *self = next;
            return Ok(false);
        }
        let generation = self
            .snapshot
            .generation
            .next()
            .ok_or(ThemeError::GenerationExhausted)?;
        next.snapshot = next.candidate(generation);
        *self = next;
        Ok(true)
    }

    fn candidate(&self, generation: ThemeGeneration) -> ThemeSnapshot {
        let effective_scheme = match self.requested.color_scheme {
            ColorSchemeChoice::Light => EffectiveScheme::Light,
            ColorSchemeChoice::Dark => EffectiveScheme::Dark,
            ColorSchemeChoice::System => self.last_system_scheme.unwrap_or(EffectiveScheme::Light),
        };
        let resolution = self
            .catalog
            .resolve(&self.requested.theme_id, effective_scheme);
        let mut notices = BTreeSet::new();
        if resolution.theme_unavailable {
            notices.insert(Notice::ThemeUnavailable);
        }
        if resolution.builtin_unavailable {
            notices.insert(Notice::BuiltinCatalogUnavailable);
        }
        notices.extend(
            resolution
                .missing_tokens
                .iter()
                .copied()
                .map(Notice::TokenFallback),
        );
        if self.requested.color_scheme == ColorSchemeChoice::System
            && let Some(notice) = self.color_unknown_notice
        {
            notices.insert(notice);
        }
        if self.motion_unknown_notice {
            notices.insert(Notice::MotionUnknown);
        }
        if self.subscription_unavailable {
            notices.insert(Notice::SubscriptionUnavailable);
        }
        let motion = match self.motion_source {
            Observed::Known(SystemMotion::NoPreference) => MotionDecision::Allow,
            Observed::Known(SystemMotion::Reduce) | Observed::Unknown => MotionDecision::Reduce,
        };
        ThemeSnapshot {
            generation,
            requested: self.requested.clone(),
            resolved_theme_id: resolution.theme_id,
            effective_scheme,
            motion,
            motion_source: self.motion_source,
            tokens: resolution.tokens,
            notices,
        }
    }
}
