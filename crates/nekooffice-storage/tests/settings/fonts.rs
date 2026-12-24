use nekooffice_appearance::ColorSchemeChoice;
use nekooffice_fonts::{
    FontFamilyName, FontField, FontFieldValue, FontPreferenceState, FontSource,
};
use nekooffice_storage::settings::{
    SettingsCompletion, SettingsConfirmed, SettingsDocument, SettingsField, SettingsFileBaseline,
    SettingsQueue, SettingsRootEpoch, SettingsTransition, SettingsValue, SettingsWriteBaseline,
};

fn fam(name: &str) -> FontFamilyName {
    FontFamilyName::parse(name).unwrap()
}
fn baseline(seed: u64) -> SettingsFileBaseline {
    SettingsFileBaseline::from_parts(
        7,
        seed,
        1000,
        0o100600,
        1,
        32,
        format!("sig-{seed}"),
        [seed as u8; 32],
    )
}
fn queue_with(bytes: &[u8]) -> SettingsQueue {
    let document = SettingsDocument::decode(bytes).unwrap();
    SettingsQueue::new(
        SettingsRootEpoch::new(1).unwrap(),
        SettingsConfirmed::new(document, SettingsWriteBaseline::Existing(baseline(1))),
    )
}
fn font(field: FontField, value: FontFieldValue) -> SettingsValue {
    SettingsValue::font(field, value).unwrap()
}
fn plan_bytes(plan: &nekooffice_storage::settings::SettingsWritePlan) -> serde_json::Value {
    serde_json::from_slice(plan.request.bytes.as_bytes()).unwrap()
}

#[test]
fn bad_font_field_is_domain_local_and_unknown_raw_fields_survive_other_domain_writes() {
    let input = br#"{
        "schema":1,
        "colorScheme":"light",
        "locale":"ja",
        "fontSource":"system",
        "uiFont":"Bad,Family",
        "unknownTop":{"keep":[1,2]},
        "fonts":{"legacy":true}
    }"#;
    let document =
        SettingsDocument::decode(input).expect("font field must not reject other domains");
    let (state, _) = document.font_preference_state();
    assert_eq!(state, FontPreferenceState::InvalidPreference);
    assert_eq!(
        document.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    let encoded = document
        .with_color_scheme(ColorSchemeChoice::Dark)
        .encode()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(encoded.as_bytes()).unwrap();
    assert_eq!(value["uiFont"], "Bad,Family");
    assert_eq!(value["unknownTop"]["keep"][1], 2);
    assert_eq!(value["fonts"]["legacy"], true);
    assert_eq!(value["colorScheme"], "dark");
}

#[test]
fn explicit_valid_field_replaces_only_that_field_and_future_source_is_read_only_state() {
    let input =
        br#"{"schema":1,"fontSource":"future-v9","uiFont":"A,B","sourceFont":"Kept","extra":1}"#;
    let document = SettingsDocument::decode(input).unwrap();
    assert_eq!(
        document.font_preference_state().0,
        FontPreferenceState::FutureSource
    );
    let patched = document
        .with_font_field(
            FontField::Ui,
            FontFieldValue::Family(Some(fam("Good Sans"))),
        )
        .unwrap();
    let value: serde_json::Value =
        serde_json::from_slice(patched.encode().unwrap().as_bytes()).unwrap();
    assert_eq!(value["uiFont"], "Good Sans");
    assert_eq!(
        value["fontSource"], "future-v9",
        "future source is preserved"
    );
    assert_eq!(value["sourceFont"], "Kept");
    assert_eq!(value["extra"], 1);

    let fixed = patched
        .with_font_field(
            FontField::Source,
            FontFieldValue::Source(FontSource::System),
        )
        .unwrap();
    let (state, pref) = fixed.font_preference_state();
    assert_eq!(state, FontPreferenceState::Valid);
    assert_eq!(pref.source, FontSource::System);
    assert_eq!(pref.ui.as_ref().unwrap().as_str(), "Good Sans");
    assert_eq!(pref.source_view.as_ref().unwrap().as_str(), "Kept");
}

#[test]
fn null_family_is_default_and_matches_missing_for_queue_semantics() {
    let document = SettingsDocument::default();
    let patched = document
        .with_font_field(FontField::EditorView, FontFieldValue::Family(None))
        .unwrap();
    let value: serde_json::Value =
        serde_json::from_slice(patched.encode().unwrap().as_bytes()).unwrap();
    assert!(value["editorViewFont"].is_null());
    let (_, pref) = patched.font_preference_state();
    assert_eq!(pref.editor_view, None);
    assert!(document.font_field_matches(FontField::EditorView, &FontFieldValue::Family(None)));
}

#[test]
fn font_subfields_merge_in_one_plan_preserve_unknowns_and_do_not_join_appearance() {
    let input = br#"{"schema":1,"unknown":"keep"}"#;
    let mut queue = queue_with(input);
    let appearance = queue.select(ColorSchemeChoice::Dark).unwrap();
    let SettingsTransition::Start(first) = appearance else {
        panic!("start")
    };
    assert_eq!(first.field, SettingsField::ColorScheme);

    assert!(matches!(
        queue
            .select_value(font(
                FontField::Ui,
                FontFieldValue::Family(Some(fam("UI A")))
            ))
            .unwrap(),
        SettingsTransition::Queued
    ));
    assert!(matches!(
        queue
            .select_value(font(
                FontField::SourceView,
                FontFieldValue::Family(Some(fam("Mono B")))
            ))
            .unwrap(),
        SettingsTransition::Queued
    ));
    let completed = queue.complete_saved(
        first.generation,
        first.root_epoch,
        first.document.clone(),
        baseline(2),
    );
    assert_eq!(completed, SettingsCompletion::Saved);
    let next = queue.next_plan().expect("font plan");
    assert_eq!(next.field, SettingsField::UiFont);
    assert_eq!(
        next.fields.len(),
        2,
        "only valid pending font fields are overlaid"
    );
    assert!(next.fields.contains(&SettingsField::UiFont));
    assert!(next.fields.contains(&SettingsField::SourceFont));
    let value = plan_bytes(&next);
    assert_eq!(value["uiFont"], "UI A");
    assert_eq!(value["sourceFont"], "Mono B");
    assert!(
        value.get("fontSource").is_none(),
        "untouched fields stay absent"
    );
    assert_eq!(value["unknown"], "keep");
    assert_eq!(value["colorScheme"], "dark");
}

#[test]
fn stale_old_font_plan_cannot_overwrite_newer_selection_and_retry_stays_in_font_group() {
    let mut queue = queue_with(br#"{"schema":1,"future":"keep"}"#);
    let SettingsTransition::Start(plan1) = queue
        .select_value(font(FontField::Ui, FontFieldValue::Family(Some(fam("A")))))
        .unwrap()
    else {
        panic!("start")
    };
    assert!(matches!(
        queue
            .select_value(font(FontField::Ui, FontFieldValue::Family(Some(fam("B")))))
            .unwrap(),
        SettingsTransition::Queued
    ));
    assert_eq!(
        queue.complete_saved(
            plan1.generation,
            plan1.root_epoch,
            plan1.document.clone(),
            baseline(2)
        ),
        SettingsCompletion::Saved
    );
    let plan2 = queue.next_plan().expect("newer plan");
    let value = plan_bytes(&plan2);
    assert_eq!(value["uiFont"], "B");
    assert_eq!(value["future"], "keep");
    assert_eq!(
        queue.complete_saved(
            plan1.generation,
            plan1.root_epoch,
            plan1.document.clone(),
            baseline(3)
        ),
        SettingsCompletion::IgnoredStale,
        "late receipt of the old plan is ignored"
    );
    assert_eq!(
        queue.complete_saved(
            plan2.generation,
            plan2.root_epoch,
            plan2.document,
            baseline(4)
        ),
        SettingsCompletion::Saved
    );
    let doc = queue.confirmed().document.clone();
    assert_eq!(
        doc.font_preference_state().1.ui.as_ref().unwrap().as_str(),
        "B"
    );
}

#[test]
fn failed_font_group_retry_includes_all_pending_font_fields() {
    let mut queue = queue_with(br#"{"schema":1}"#);
    let SettingsTransition::Start(first) = queue.select(ColorSchemeChoice::Dark).unwrap() else {
        panic!("start")
    };
    queue
        .select_value(font(
            FontField::Source,
            FontFieldValue::Source(FontSource::System),
        ))
        .unwrap();
    queue
        .select_value(font(
            FontField::CjkFamily,
            FontFieldValue::Family(Some(fam("CJK"))),
        ))
        .unwrap();
    queue.complete_saved(
        first.generation,
        first.root_epoch,
        first.document.clone(),
        baseline(2),
    );
    let font_plan = queue.next_plan().unwrap();
    assert_eq!(
        queue.complete_refused(font_plan.generation, font_plan.root_epoch),
        SettingsCompletion::Failed
    );
    assert!(queue.can_retry_plan_for(SettingsField::FontSource));
    let retry = queue
        .retry_plan_for(SettingsField::CjkFontFamily)
        .expect("font retry");
    assert_eq!(retry.fields.len(), 2);
    let value = plan_bytes(&retry);
    assert_eq!(value["fontSource"], "system");
    assert_eq!(value["cjkFontFamily"], "CJK");
    assert!(!retry.fields.contains(&SettingsField::ColorScheme));
    assert_eq!(
        value["colorScheme"], "dark",
        "confirmed appearance is carried unchanged, not rewritten"
    );
}

#[test]
fn mismatched_field_and_value_are_rejected_at_every_public_boundary() {
    use nekooffice_fonts::{FontFieldMismatch, FontFieldUpdate};
    let family = FontFieldValue::Family(Some(fam("Wrong Slot")));
    let source = FontFieldValue::Source(FontSource::System);
    assert_eq!(
        FontFieldUpdate::new(FontField::Source, family.clone()),
        Err(FontFieldMismatch)
    );
    assert_eq!(
        FontFieldUpdate::new(FontField::Ui, source.clone()),
        Err(FontFieldMismatch)
    );
    assert_eq!(
        SettingsValue::font(FontField::Source, family.clone()),
        Err(nekooffice_storage::settings::SettingsQueueError::InvalidFontField)
    );
    assert_eq!(
        SettingsValue::font(FontField::Ui, source.clone()),
        Err(nekooffice_storage::settings::SettingsQueueError::InvalidFontField)
    );
    let document = SettingsDocument::default();
    assert_eq!(
        document.with_font_field(FontField::Source, family),
        Err(FontFieldMismatch)
    );
    assert_eq!(
        document.with_font_field(FontField::Ui, source),
        Err(FontFieldMismatch)
    );
    let mut queue = queue_with(br#"{"schema":1}"#);
    assert_eq!(
        queue.select_font_field(FontField::Source, FontFieldValue::Family(None)),
        Err(nekooffice_storage::settings::SettingsQueueError::InvalidFontField)
    );
    assert_eq!(
        queue.select_font_field(FontField::Ui, FontFieldValue::Source(FontSource::Bundled)),
        Err(nekooffice_storage::settings::SettingsQueueError::InvalidFontField)
    );
    let encoded = document.encode().unwrap();
    assert_eq!(
        encoded.as_bytes(),
        SettingsDocument::default().encode().unwrap().as_bytes()
    );
}
