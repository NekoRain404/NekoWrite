use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, Message, MessageArg, MessageId, RawMessage, Template,
};

#[test]
fn interpolation_is_single_pass_and_values_are_not_templates() {
    let set = builtin_catalogs().unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    let message = Message::with_text(MessageId::LanguageUnknownOption, "tag", "{tag} <b>");
    assert_eq!(
        resolved.render(&message).unwrap(),
        "Other: {tag} <b> (English fallback)"
    );
}

#[test]
fn argument_names_and_types_are_checked() {
    let template = Template::parse("Other: {tag} (fallback)").unwrap();
    let good = Message::with_text(MessageId::LanguageUnknownOption, "tag", "fr");
    assert_eq!(
        template.render(&good),
        Ok("Other: fr (fallback)".to_owned())
    );
    let wrong_name = Message::with_text(MessageId::LanguageUnknownOption, "nope", "fr");
    assert!(template.render(&wrong_name).is_err());
    let wrong_type = Message {
        id: MessageId::LanguageUnknownOption,
        args: vec![("tag", MessageArg::Count(2))],
    };
    let set = builtin_catalogs().unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    assert!(resolved.render(&wrong_type).is_err());
}

#[test]
fn non_ascii_and_long_values_are_preserved() {
    let set = builtin_catalogs().unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("ja").unwrap()])
        .unwrap();
    let long = "日本語の長いラベル".repeat(20);
    let message = Message::with_text(MessageId::LanguageUnknownOption, "tag", &long);
    assert!(resolved.render(&message).unwrap().contains(&long));
}

#[test]
fn missing_noncritical_uses_placeholder() {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = match id {
                MessageId::LanguageUnknownOption | MessageId::LanguageOtherOption => "{tag}",
                MessageId::FontFallbackBundled => "{family} {fallback}",
                MessageId::NoteCloseTabTitle | MessageId::NoteCloseWindowTitle => {
                    "{display} {title}"
                }
                MessageId::FontCheckingFamily
                | MessageId::FontCjkAppliedFamily
                | MessageId::FontUsingSelected
                | MessageId::FontUsingDefault
                | MessageId::FontFallbackPlatform => "{family}",
                _ => "x",
            };
            RawMessage::plain(id, text)
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    assert_eq!(
        resolved.render(&Message::new(MessageId::StatusLoaded)),
        Ok("[unavailable]".to_owned())
    );
    for id in MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.key().starts_with("startup."))
    {
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{id:?}"
        );
    }
    assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
        diagnostic,
        nekooffice_localization::Diagnostic::MissingMessage {
            id: MessageId::StatusLoaded,
            ..
        }
    )));
}

#[test]
fn missing_critical_label_reports_disabled_control_signal() {
    let locale = LanguageTag::parse("en").unwrap();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &[]).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    assert_eq!(
        resolved.render(&Message::new(MessageId::Close)),
        Err(nekooffice_localization::RenderError::MissingCritical(
            MessageId::Close
        ))
    );
    assert_eq!(
        resolved.render(&Message::new(MessageId::StatusLoaded)),
        Ok("[unavailable]".to_owned())
    );
}

#[test]
fn startup_copy_is_literal_without_placeholders() {
    let set = builtin_catalogs().unwrap();
    let ids: Vec<MessageId> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.key().starts_with("startup.") && id.argument_names().is_empty())
        .collect();
    assert!(ids.len() >= 27);
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
        for id in &ids {
            assert!(!id.critical(), "{locale} {id:?}");
            let rendered = resolved.render(&Message::new(*id)).unwrap();
            assert!(
                !rendered.contains('{') && !rendered.contains('}'),
                "{locale} {id:?}: {rendered:?}"
            );
        }
    }
}
