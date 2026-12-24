//! Immutable appearance snapshot and its monotonic generation.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

use crate::preference::{AppearancePreference, Observed, SystemMotion, ThemeId};
use crate::tokens::{Rgb, TokenId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveScheme {
    Light,
    Dark,
}

/// Consumers may act only on the computed decision; `Allow` exists solely for
/// a known explicit no-preference reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionDecision {
    Reduce,
    Allow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    ThemeUnavailable,
    BuiltinCatalogUnavailable,
    TokenFallback(TokenId),
    SystemColorUnknownInitial,
    SystemColorUnknownKeepingLast,
    MotionUnknown,
    SubscriptionUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThemeGeneration(NonZeroU64);

impl ThemeGeneration {
    pub const fn initial() -> Self {
        // NonZeroU64::new(1) is a compile-time constant in effect.
        match NonZeroU64::new(1) {
            Some(value) => Self(value),
            None => unreachable!(),
        }
    }

    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }

    pub fn next(self) -> Option<Self> {
        self.0.get().checked_add(1).and_then(Self::new)
    }
}

/// Full observable state. Every field participates in equality so a
/// preference-only or notice-only change still advances generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSnapshot {
    pub generation: ThemeGeneration,
    pub requested: AppearancePreference,
    pub resolved_theme_id: ThemeId,
    pub effective_scheme: EffectiveScheme,
    pub motion: MotionDecision,
    pub motion_source: Observed<SystemMotion>,
    pub tokens: BTreeMap<TokenId, Rgb>,
    pub notices: BTreeSet<Notice>,
}
