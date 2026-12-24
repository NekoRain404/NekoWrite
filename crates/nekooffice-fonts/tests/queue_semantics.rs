use nekooffice_fonts::*;

#[test]
fn top_level_field_keys_match_appendix_f() {
    assert_eq!(FontField::Source.json_key(), "fontSource");
    assert_eq!(FontField::CjkFamily.json_key(), "cjkFontFamily");
    assert_eq!(FontField::Ui.json_key(), "uiFont");
    assert_eq!(FontField::SourceView.json_key(), "sourceFont");
    assert_eq!(FontField::EditorView.json_key(), "editorViewFont");
    assert_eq!(FontField::ALL.len(), 5);
}

#[test]
fn family_names_are_trimmed_but_not_case_or_unicode_folded() {
    assert_eq!(
        FontFamilyName::parse("  Noto Sans CJK SC  ")
            .unwrap()
            .as_str(),
        "Noto Sans CJK SC"
    );
    assert_ne!(
        FontFamilyName::parse("Noto Sans").unwrap(),
        FontFamilyName::parse("noto sans").unwrap()
    );
    for bad in [
        "",
        "A,B",
        "A\"B",
        "A\\B",
        "A\nB",
        "A\0B",
        "A\tB",
        &"x".repeat(257),
    ] {
        assert!(FontFamilyName::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn preference_decodes_missing_null_and_explicit_fields() {
    let (state, pref) = decode_preference(&PreferenceFields::default());
    assert_eq!(state, FontPreferenceState::Valid);
    assert_eq!(pref, FontPreference::default());
    let fields = PreferenceFields {
        source: WireValue::Text("system".into()),
        cjk_family: WireValue::Null,
        ui: WireValue::Text(" System Sans ".into()),
        source_view: WireValue::Null,
        editor_view: WireValue::Text("Noto Mono".into()),
    };
    let (state, pref) = decode_preference(&fields);
    assert_eq!(state, FontPreferenceState::Valid);
    assert_eq!(pref.source, FontSource::System);
    assert_eq!(pref.ui.as_ref().unwrap().as_str(), "System Sans");
    assert_eq!(pref.source_view, None);
    assert_eq!(pref.editor_view.as_ref().unwrap().as_str(), "Noto Mono");
    assert_ne!(pref.ui, pref.source_view);
}

#[test]
fn invalid_known_fields_and_future_sources_stay_distinct() {
    let fields = PreferenceFields {
        ui: WireValue::Text("Bad,Family".into()),
        ..Default::default()
    };
    assert_eq!(
        decode_preference(&fields).0,
        FontPreferenceState::InvalidPreference
    );
    let fields = PreferenceFields {
        cjk_family: WireValue::Other,
        ..Default::default()
    };
    assert_eq!(
        decode_preference(&fields).0,
        FontPreferenceState::InvalidPreference
    );
    let fields = PreferenceFields {
        source: WireValue::Text("future-source".into()),
        ..Default::default()
    };
    let (state, pref) = decode_preference(&fields);
    assert_eq!(state, FontPreferenceState::FutureSource);
    assert_eq!(
        pref,
        FontPreference::default(),
        "future source is not interpreted"
    );
}

#[test]
fn catalog_merges_exact_family_variants_and_monospace_tristate() {
    let f = FontFamilyName::parse("Merged").unwrap();
    let v = |weight, variable| FontVariant {
        weight,
        italic: false,
        oblique: false,
        stretch: 5,
        variable,
    };
    let one = FontFamily {
        name: f.clone(),
        variants: vec![v(400, false)],
        monospace: Monospace::Monospaced,
        coverage: Coverage::Unverified,
    };
    let two = FontFamily {
        name: f.clone(),
        variants: vec![v(700, false), v(400, false)],
        monospace: Monospace::Monospaced,
        coverage: Coverage::Unverified,
    };
    let three = FontFamily {
        name: f,
        variants: vec![v(400, true)],
        monospace: Monospace::Proportional,
        coverage: Coverage::Declared(vec![(0x20, 0x7e)]),
    };
    let catalog = Catalog::from_system([one, two, three]);
    let family = catalog
        .family(&FontFamilyName::parse("Merged").unwrap())
        .unwrap();
    assert_eq!(family.variants.len(), 3);
    assert_eq!(family.monospace, Monospace::Unknown);
    assert_eq!(family.coverage, Coverage::Declared(vec![(0x20, 0x7e)]));
}

#[test]
fn role_family_access_and_immutable_field_update_are_distinct() {
    let base = FontPreference::default();
    let ui = FontFamilyName::parse("UI").unwrap();
    let next = base
        .with_field(FontField::Ui, FontFieldValue::Family(Some(ui.clone())))
        .unwrap();
    assert_eq!(next.family(FontRole::Ui), Some(&ui));
    assert_eq!(next.family(FontRole::SourceView), None);
    assert_eq!(next.family(FontRole::EditorView), None);
    assert_eq!(next.cjk_family, None);
    assert_eq!(base.family(FontRole::Ui), None);
}

#[test]
fn generation_and_diagnostics_are_separate_monotonic_counters() {
    let generation = FontGeneration::default();
    assert_eq!(generation.get(), 0);
    assert_eq!(generation.next().unwrap().get(), 1);
    let diagnostics = FontDiagnosticsRevision::default();
    assert_eq!(diagnostics.next().unwrap().get(), 1);
}

#[test]
fn with_field_rejects_a_value_for_another_field_kind() {
    let preference = FontPreference::default();
    assert_eq!(
        preference.with_field(FontField::Source, FontFieldValue::Family(None)),
        Err(FontFieldMismatch)
    );
    assert_eq!(
        preference.with_field(FontField::Ui, FontFieldValue::Source(FontSource::System)),
        Err(FontFieldMismatch)
    );
    assert!(
        preference
            .with_field(
                FontField::Ui,
                FontFieldValue::Family(Some(FontFamilyName::parse("A").unwrap()))
            )
            .is_ok()
    );
}

#[test]
fn invalid_repair_only_targets_invalid_known_fields_and_never_touches_future_source() {
    let fields = PreferenceFields {
        source: WireValue::Null,
        cjk_family: WireValue::Other,
        ui: WireValue::Other,
        source_view: WireValue::Text("Keep Sans".into()),
        editor_view: WireValue::Null,
    };
    assert_eq!(
        decode_preference(&fields).0,
        FontPreferenceState::InvalidPreference
    );
    let repairs = repair_invalid_fields(&fields);
    assert_eq!(repairs.len(), 3);
    assert!(
        repairs.contains(
            &FontFieldUpdate::new(
                FontField::Source,
                FontFieldValue::Source(FontSource::Bundled)
            )
            .unwrap()
        )
    );
    assert!(repairs.contains(
        &FontFieldUpdate::new(FontField::CjkFamily, FontFieldValue::Family(None)).unwrap()
    ));
    assert!(
        repairs
            .contains(&FontFieldUpdate::new(FontField::Ui, FontFieldValue::Family(None)).unwrap())
    );
    assert!(
        !repairs
            .iter()
            .any(|update| update.field() == FontField::SourceView)
    );

    let future = PreferenceFields {
        source: WireValue::Text("future-v9".into()),
        ui: WireValue::Text("Bad,Family".into()),
        ..Default::default()
    };
    assert_eq!(
        decode_preference(&future).0,
        FontPreferenceState::FutureSource
    );
    assert!(repair_invalid_fields(&future).is_empty());
}
