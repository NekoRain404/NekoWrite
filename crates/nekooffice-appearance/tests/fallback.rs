use nekooffice_appearance::{
    CatalogError, EffectiveScheme, Notice, SystemColor, SystemMotion, ThemeCatalog,
    ThemeCoordinator, ThemeId, TokenId, base_tokens, contrast_ratio,
};

fn catalog_without_token(token: &str) -> ThemeCatalog {
    let base = r##"{
      "schemaVersion": 1,
      "themes": [{
        "id": "builtin",
        "version": 1,
        "variants": {
          "light": {"canvas": "#fbfaf6", "panel": "#fffefb", "selected": "#e7e5df", "border": "#e7e3db", "text": "#292a27", "muted": "#706d68"},
          "dark": {"canvas": "#171714", "panel": "#24241f", "selected": "#393832", "border": "#37362f", "text": "#f0eee8", "muted": "#a5a198"}
        }
      }]
    }"##;
    let removed = base
        .replace(&format!(", \"{token}\": \"{}\"", value_for(token, 0)), "")
        .replace(&format!(", \"{token}\": \"{}\"", value_for(token, 1)), "");
    ThemeCatalog::parse(removed.as_bytes()).expect("variant with missing token still validates")
}

fn value_for(token: &str, scheme: usize) -> &'static str {
    match (token, scheme) {
        ("canvas", 0) => "#fbfaf6",
        ("canvas", 1) => "#171714",
        ("panel", 0) => "#fffefb",
        ("panel", 1) => "#24241f",
        ("selected", 0) => "#e7e5df",
        ("selected", 1) => "#393832",
        ("border", 0) => "#e7e3db",
        ("border", 1) => "#37362f",
        ("text", 0) => "#292a27",
        ("text", 1) => "#f0eee8",
        ("muted", 0) => "#706d68",
        ("muted", 1) => "#a5a198",
        _ => unreachable!(),
    }
}

#[test]
fn missing_token_uses_same_scheme_immutable_base_deterministically() {
    let catalog = catalog_without_token("muted");
    let mut light = ThemeCoordinator::new(catalog.clone());
    let _ = light.select_color(nekooffice_appearance::ColorSchemeChoice::Light);
    let snapshot = light.snapshot();
    assert_eq!(
        snapshot.tokens[&TokenId::Muted],
        base_tokens(EffectiveScheme::Light)[&TokenId::Muted]
    );
    assert!(
        snapshot
            .notices
            .contains(&Notice::TokenFallback(TokenId::Muted))
    );
    assert!((0..=255).any(|channel| channel == snapshot.tokens[&TokenId::Muted].channels().0));
    let mut dark = ThemeCoordinator::new(catalog);
    let _ = dark.select_color(nekooffice_appearance::ColorSchemeChoice::Dark);
    assert_eq!(
        dark.snapshot().tokens[&TokenId::Muted],
        base_tokens(EffectiveScheme::Dark)[&TokenId::Muted]
    );
    assert_ne!(
        light.snapshot().tokens[&TokenId::Muted],
        dark.snapshot().tokens[&TokenId::Muted]
    );
}

#[test]
fn builtin_has_no_fallback_and_uses_existing_constant_values() {
    let mut coordinator = ThemeCoordinator::new(ThemeCatalog::builtin().expect("builtin"));
    for (choice, scheme) in [
        (
            nekooffice_appearance::ColorSchemeChoice::Light,
            EffectiveScheme::Light,
        ),
        (
            nekooffice_appearance::ColorSchemeChoice::Dark,
            EffectiveScheme::Dark,
        ),
    ] {
        let _ = coordinator.select_color(choice);
        let snapshot = coordinator.snapshot();
        assert!(
            !snapshot
                .notices
                .iter()
                .any(|notice| matches!(notice, Notice::TokenFallback(_)))
        );
        assert_eq!(snapshot.tokens, base_tokens(scheme));
        assert!(
            contrast_ratio(
                snapshot.tokens[&TokenId::Text],
                snapshot.tokens[&TokenId::Panel]
            ) >= 4.5
        );
        assert!(
            contrast_ratio(
                snapshot.tokens[&TokenId::Muted],
                snapshot.tokens[&TokenId::Panel]
            ) >= 4.5
        );
        assert!(
            contrast_ratio(
                snapshot.tokens[&TokenId::Text],
                snapshot.tokens[&TokenId::Selected]
            ) >= 4.5
        );
    }
}

#[test]
fn unknown_persisted_theme_is_preserved_but_resolves_builtin_with_warning() {
    let catalog = ThemeCatalog::builtin().expect("builtin");
    let unknown = ThemeId::parse("future-pack").expect("syntax");
    assert!(!catalog.contains(&unknown));
    let mut coordinator = ThemeCoordinator::new(catalog);
    let preference = nekooffice_appearance::AppearancePreference {
        theme_id: unknown.clone(),
        color_scheme: nekooffice_appearance::ColorSchemeChoice::Dark,
    };
    let _ = coordinator.adopt_persisted(preference.clone());
    assert_eq!(coordinator.snapshot().requested.theme_id, unknown);
    assert_eq!(coordinator.snapshot().resolved_theme_id, ThemeId::builtin());
    assert_eq!(
        coordinator.snapshot().effective_scheme,
        EffectiveScheme::Dark
    );
    assert!(
        coordinator
            .snapshot()
            .notices
            .contains(&Notice::ThemeUnavailable)
    );
    assert_eq!(
        coordinator.select_theme(unknown.clone()),
        Err(nekooffice_appearance::ThemeError::UnknownTheme)
    );
    assert_eq!(coordinator.select_theme(ThemeId::builtin()), Ok(true));
    assert!(
        !coordinator
            .snapshot()
            .notices
            .contains(&Notice::ThemeUnavailable)
    );
}

#[test]
fn missing_builtin_catalog_uses_base_palette_not_black_or_transparent() {
    let mut coordinator = ThemeCoordinator::new(ThemeCatalog::empty());
    let _ = coordinator.apply_system_read(
        nekooffice_appearance::Observed::Known(SystemColor::NoPreference),
        nekooffice_appearance::Observed::Known(SystemMotion::Reduce),
    );
    let snapshot = coordinator.snapshot();
    assert_eq!(snapshot.tokens, base_tokens(EffectiveScheme::Light));
    assert!(
        snapshot
            .notices
            .contains(&Notice::BuiltinCatalogUnavailable)
    );
    assert!(
        snapshot
            .notices
            .contains(&Notice::TokenFallback(TokenId::Canvas))
    );
    assert_ne!(snapshot.tokens[&TokenId::Text].channels(), (0, 0, 0));
}

#[test]
fn invalid_future_theme_catalog_is_rejected_without_partial_values() {
    assert_eq!(
        ThemeCatalog::parse(br##"{"schemaVersion":2,"themes":[]}"##),
        Err(CatalogError::UnsupportedSchema)
    );
}
