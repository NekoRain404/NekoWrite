use nekooffice_appearance::{
    AppearancePreference, ColorSchemeChoice, EffectiveScheme, MotionDecision, Notice, Observed,
    SystemColor, SystemMotion, ThemeCatalog, ThemeCoordinator, ThemeError, ThemeGeneration,
    ThemeId,
};

fn coordinator() -> ThemeCoordinator {
    ThemeCoordinator::new(ThemeCatalog::builtin().expect("builtin"))
}

fn known(
    color: SystemColor,
    motion: SystemMotion,
) -> (Observed<SystemColor>, Observed<SystemMotion>) {
    (Observed::Known(color), Observed::Known(motion))
}

#[test]
fn initial_snapshot_disables_motion_without_warning_before_first_result() {
    let coordinator = coordinator();
    let snapshot = coordinator.snapshot();
    assert_eq!(snapshot.motion, MotionDecision::Reduce);
    assert_eq!(snapshot.motion_source, Observed::Unknown);
    assert_eq!(snapshot.effective_scheme, EffectiveScheme::Light);
    assert!(!snapshot.notices.contains(&Notice::MotionUnknown));
    assert!(
        !snapshot
            .notices
            .contains(&Notice::SystemColorUnknownInitial)
    );
    assert_eq!(snapshot.generation, ThemeGeneration::initial());
}

#[test]
fn only_known_no_preference_allows_and_unknown_failure_immediately_reduces() {
    let mut coordinator = coordinator();
    let (color, motion) = known(SystemColor::Dark, SystemMotion::NoPreference);
    assert_eq!(coordinator.apply_system_read(color, motion), Ok(true));
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Dark
    );
    assert_eq!(coordinator.snapshot().motion, MotionDecision::Allow);
    assert_eq!(
        coordinator.snapshot().motion_source,
        Observed::Known(SystemMotion::NoPreference)
    );

    let (color, _) = known(SystemColor::Dark, SystemMotion::Reduce);
    assert_eq!(
        coordinator.apply_system_read(color, Observed::Unknown),
        Ok(true)
    );
    assert_eq!(coordinator.snapshot().motion, MotionDecision::Reduce);
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Dark
    );
    assert!(
        coordinator
            .snapshot()
            .notices
            .contains(&Notice::MotionUnknown)
    );

    assert_eq!(
        coordinator.apply_system_read(Observed::Unknown, Observed::Unknown),
        Ok(true)
    );
    assert!(
        coordinator
            .snapshot()
            .notices
            .contains(&Notice::SystemColorUnknownKeepingLast)
    );
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Dark
    );
}

#[test]
fn no_preference_color_maps_to_light_without_unknown_warning() {
    let mut coordinator = coordinator();
    let (color, motion) = known(SystemColor::NoPreference, SystemMotion::Reduce);
    assert_eq!(coordinator.apply_system_read(color, motion), Ok(true));
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Light
    );
    assert!(
        !coordinator
            .snapshot()
            .notices
            .contains(&Notice::SystemColorUnknownInitial)
    );
    assert!(
        !coordinator
            .snapshot()
            .notices
            .contains(&Notice::SystemColorUnknownKeepingLast)
    );
}

#[test]
fn first_unknown_color_uses_light_and_warns() {
    let mut coordinator = coordinator();
    assert_eq!(
        coordinator.apply_system_read(Observed::Unknown, Observed::Unknown),
        Ok(true)
    );
    let snapshot = coordinator.snapshot();
    assert_eq!(snapshot.effective_scheme, EffectiveScheme::Light);
    assert!(
        snapshot
            .notices
            .contains(&Notice::SystemColorUnknownInitial)
    );
    assert!(snapshot.notices.contains(&Notice::MotionUnknown));
    assert_eq!(snapshot.motion, MotionDecision::Reduce);
}

#[test]
fn manual_color_is_isolated_from_os_changes_while_motion_follows() {
    let mut coordinator = coordinator();
    assert_eq!(coordinator.select_color(ColorSchemeChoice::Light), Ok(true));
    let before = coordinator.snapshot().generation;
    let (color, motion) = known(SystemColor::Dark, SystemMotion::NoPreference);
    assert_eq!(coordinator.apply_system_read(color, motion), Ok(true));
    assert_eq!(
        coordinator.snapshot().requested.color_scheme,
        ColorSchemeChoice::Light
    );
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Light
    );
    assert_ne!(coordinator.snapshot().generation, before);
    assert_eq!(coordinator.snapshot().motion, MotionDecision::Allow);

    let before_motion = coordinator.snapshot().generation;
    let (color, motion) = known(SystemColor::Light, SystemMotion::Reduce);
    assert_eq!(coordinator.apply_system_read(color, motion), Ok(true));
    assert_eq!(coordinator.snapshot().motion, MotionDecision::Reduce);
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Light
    );
    assert!(coordinator.snapshot().generation > before_motion);

    let (color, motion) = known(SystemColor::Dark, SystemMotion::Reduce);
    let frozen = coordinator.snapshot().clone();
    assert_eq!(coordinator.apply_system_read(color, motion), Ok(false));
    assert_eq!(coordinator.snapshot(), &frozen);
}

#[test]
fn switching_to_system_uses_last_known_scheme_without_rewriting_preference_on_read() {
    let mut coordinator = coordinator();
    let (color, motion) = known(SystemColor::Dark, SystemMotion::Reduce);
    let _ = coordinator.apply_system_read(color, motion);
    let _ = coordinator.select_color(ColorSchemeChoice::Light);
    let (color, motion) = known(SystemColor::Dark, SystemMotion::Reduce);
    let _ = coordinator.apply_system_read(color, motion);
    assert_eq!(
        coordinator.select_color(ColorSchemeChoice::System),
        Ok(true)
    );
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Dark
    );
    assert!(coordinator.snapshot().requested.color_scheme == ColorSchemeChoice::System);
}

#[test]
fn every_observable_field_change_advances_generation_and_equal_result_suppresses() {
    let mut coordinator = coordinator();
    let initial = coordinator.snapshot().clone();
    // Unknown color with no previous value introduces both warnings.
    let _ = coordinator.apply_system_read(Observed::Unknown, Observed::Unknown);
    let first = coordinator.snapshot().clone();
    assert!(first.generation > initial.generation);
    assert_ne!(first.notices, initial.notices);
    // Same result again is fully suppressed.
    assert_eq!(
        coordinator.apply_system_read(Observed::Unknown, Observed::Unknown),
        Ok(false)
    );
    assert_eq!(coordinator.snapshot(), &first);
    // Preference-only change is observable.
    let _ = coordinator.select_color(ColorSchemeChoice::Dark);
    assert!(coordinator.snapshot().generation > first.generation);
    let snapshot = coordinator.snapshot().clone();
    let _ = coordinator.adopt_persisted_fields(None, Some(ColorSchemeChoice::Dark));
    assert_eq!(coordinator.snapshot(), &snapshot);
}

#[test]
fn subscription_notice_is_observable_and_clears() {
    let mut coordinator = coordinator();
    let base = coordinator.snapshot().generation;
    assert_eq!(coordinator.set_subscription_available(false), Ok(true));
    assert!(
        coordinator
            .snapshot()
            .notices
            .contains(&Notice::SubscriptionUnavailable)
    );
    let mid = coordinator.snapshot().generation;
    assert!(mid > base);
    assert_eq!(coordinator.set_subscription_available(false), Ok(false));
    assert_eq!(coordinator.set_subscription_available(true), Ok(true));
    assert!(
        !coordinator
            .snapshot()
            .notices
            .contains(&Notice::SubscriptionUnavailable)
    );
    assert!(coordinator.snapshot().generation > mid);
}

#[test]
fn generation_overflow_rejects_change_and_keeps_old_snapshot() {
    let seed = ThemeGeneration::new(u64::MAX).expect("max");
    let catalog = ThemeCatalog::builtin().expect("builtin");
    let mut coordinator = ThemeCoordinator::with_generation_seed(catalog, seed);
    let before = coordinator.snapshot().clone();
    assert_eq!(
        coordinator.select_color(ColorSchemeChoice::Dark),
        Err(ThemeError::GenerationExhausted)
    );
    assert_eq!(coordinator.snapshot(), &before);
    assert_eq!(
        coordinator.preference().color_scheme,
        ColorSchemeChoice::System
    );
    assert_eq!(
        coordinator.apply_system_read(Observed::Unknown, Observed::Unknown),
        Err(ThemeError::GenerationExhausted)
    );
    assert_eq!(coordinator.snapshot(), &before);
}

#[test]
fn unknown_theme_changes_color_without_rewriting_requested_id() {
    let mut coordinator = coordinator();
    let unknown = ThemeId::parse("later-theme").expect("id");
    let preference = AppearancePreference {
        theme_id: unknown.clone(),
        color_scheme: ColorSchemeChoice::System,
    };
    let _ = coordinator.adopt_persisted(preference);
    let _ = coordinator.select_color(ColorSchemeChoice::Dark);
    assert_eq!(coordinator.snapshot().requested.theme_id, unknown);
    assert_eq!(
        coordinator.snapshot().requested.color_scheme,
        ColorSchemeChoice::Dark
    );
    assert!(
        coordinator
            .snapshot()
            .notices
            .contains(&Notice::ThemeUnavailable)
    );
    let _ = coordinator.reset_to_default();
    assert_eq!(
        coordinator.snapshot().requested,
        AppearancePreference::default()
    );
    assert!(
        !coordinator
            .snapshot()
            .notices
            .contains(&Notice::ThemeUnavailable)
    );
}

#[test]
fn manual_color_suppresses_system_color_unknown_warning_until_system_is_chosen() {
    let mut coordinator = coordinator();
    assert_eq!(coordinator.select_color(ColorSchemeChoice::Dark), Ok(true));
    assert_eq!(
        coordinator.apply_system_read(Observed::Unknown, Observed::Known(SystemMotion::Reduce)),
        Ok(true)
    );
    let manual = coordinator.snapshot();
    assert_eq!(manual.effective_scheme, EffectiveScheme::Dark);
    assert!(!manual.notices.contains(&Notice::SystemColorUnknownInitial));
    assert!(
        !manual
            .notices
            .contains(&Notice::SystemColorUnknownKeepingLast)
    );
    assert_eq!(
        coordinator.select_color(ColorSchemeChoice::System),
        Ok(true)
    );
    let system = coordinator.snapshot();
    assert_eq!(system.effective_scheme, EffectiveScheme::Light);
    assert!(system.notices.contains(&Notice::SystemColorUnknownInitial));
}
