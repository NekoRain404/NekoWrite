use nekooffice_appearance::{CatalogError, ThemeCatalog, TokenId};

const VALID: &str = r##"{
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

#[test]
fn builtin_catalog_is_complete_and_matches_existing_palette() {
    let catalog = ThemeCatalog::builtin().expect("builtin validates");
    assert_eq!(catalog.schema_version(), 1);
    assert_eq!(catalog.ids().count(), 1);
    let theme = catalog
        .theme(&nekooffice_appearance::ThemeId::builtin())
        .expect("builtin theme");
    assert_eq!(theme.version(), 1);
    for token in TokenId::ALL {
        assert!(
            theme
                .variant(nekooffice_appearance::EffectiveScheme::Light)
                .tokens()
                .contains_key(&token)
        );
        assert!(
            theme
                .variant(nekooffice_appearance::EffectiveScheme::Dark)
                .tokens()
                .contains_key(&token)
        );
    }
    assert_eq!(
        theme
            .variant(nekooffice_appearance::EffectiveScheme::Light)
            .tokens()[&TokenId::Panel]
            .channels(),
        (0xff, 0xfe, 0xfb)
    );
}

#[test]
fn future_schema_and_duplicate_keys_reject() {
    assert_eq!(
        ThemeCatalog::parse(br##"{"schemaVersion":2,"themes":[]}"##),
        Err(CatalogError::UnsupportedSchema)
    );
    let duplicate = r##"{"schemaVersion":1,"schemaVersion":1,"themes":[]}"##;
    assert_eq!(
        ThemeCatalog::parse(duplicate.as_bytes()),
        Err(CatalogError::DuplicateKey)
    );
}

#[test]
fn duplicate_empty_and_unknown_content_rejects() {
    let duplicate_id = r##"{"schemaVersion":1,"themes":[
      {"id":"builtin","version":1,"variants":{"light":{},"dark":{}}},
      {"id":"builtin","version":1,"variants":{"light":{},"dark":{}}}
    ]}"##;
    assert_eq!(
        ThemeCatalog::parse(duplicate_id.as_bytes()),
        Err(CatalogError::DuplicateThemeId)
    );
    for id in ["", "-bad", "Bad", "a/b", &"a".repeat(65)] {
        let bad = VALID.replace("\"id\": \"builtin\"", &format!("\"id\": \"{id}\""));
        assert_eq!(
            ThemeCatalog::parse(bad.as_bytes()),
            Err(CatalogError::InvalidThemeId)
        );
    }
    let token = VALID.replace("\"canvas\"", "\"unknown-token\"");
    assert_eq!(
        ThemeCatalog::parse(token.as_bytes()),
        Err(CatalogError::InvalidToken)
    );
    for bad in [
        "#FBFaf6",
        "#fff",
        "red",
        "rgba(1,2,3,1)",
        "url(x)",
        "#gggggg",
    ] {
        let color = VALID.replace("#fbfaf6", bad);
        assert_eq!(
            ThemeCatalog::parse(color.as_bytes()),
            Err(CatalogError::InvalidColor)
        );
    }
    let missing =
        r##"{"schemaVersion":1,"themes":[{"id":"builtin","version":1,"variants":{"light":{}}}]}"##;
    assert_eq!(
        ThemeCatalog::parse(missing.as_bytes()),
        Err(CatalogError::MissingVariant)
    );
}

#[test]
fn token_order_does_not_change_parsed_catalog_or_input_order() {
    let reordered = r##"{
      "themes": [{
        "variants": {
          "dark": {"muted":"#a5a198","text":"#f0eee8","border":"#37362f","selected":"#393832","panel":"#24241f","canvas":"#171714"},
          "light": {"muted":"#706d68","text":"#292a27","border":"#e7e3db","selected":"#e7e5df","panel":"#fffefb","canvas":"#fbfaf6"}
        },
        "version": 1,
        "id": "builtin"
      }],
      "schemaVersion": 1
    }"##;
    assert_eq!(
        ThemeCatalog::parse(VALID.as_bytes()).expect("valid"),
        ThemeCatalog::parse(reordered.as_bytes()).expect("reordered")
    );
}
