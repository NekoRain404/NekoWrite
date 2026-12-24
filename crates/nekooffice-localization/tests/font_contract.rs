use nekooffice_localization::*;

fn resolve(locale: &str) -> ResolvedCatalog {
    let set = builtin::builtin_catalogs().unwrap();
    set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap()
}

#[test]
fn frozen_font_copy_and_multi_argument_render_in_all_six_locales() {
    let en = resolve("en");
    let fallback = Message::with_texts(
        MessageId::FontFallbackBundled,
        &[("family", "Gone Sans"), ("fallback", "Noto Sans CJK SC")],
    );
    assert_eq!(
        en.render(&fallback).unwrap(),
        "Selected font “Gone Sans” is unavailable. Showing the bundled fallback “Noto Sans CJK SC”. Your choice was kept."
    );
    assert_eq!(
        en.render(&Message::with_text(
            MessageId::FontCheckingFamily,
            "family",
            "A"
        ))
        .unwrap(),
        "Checking whether “A” is available…"
    );
    assert_eq!(
        en.render(&Message::new(MessageId::FontPreviewOnly))
            .unwrap(),
        "Preview only — these preferences do not change app views yet."
    );
    assert_eq!(
        en.render(&Message::new(MessageId::FontSavedSession))
            .unwrap(),
        "Saved for this session; preview only — not yet applied to app views."
    );
    for locale in ["zh-CN", "zh-TW", "ja", "ko", "es"] {
        let resolved = resolve(locale);
        for id in MessageId::ALL
            .iter()
            .copied()
            .filter(|id| id.key().starts_with("settings.fonts."))
        {
            let message = if id == MessageId::FontFallbackBundled {
                Message::with_texts(id, &[("family", "F"), ("fallback", "B")])
            } else if !id.argument_names().is_empty() {
                Message::with_text(id, "family", "F")
            } else {
                Message::new(id)
            };
            let rendered = resolved.render(&message).expect(locale);
            assert!(
                !rendered.is_empty() && !rendered.contains('{'),
                "{locale} {id:?}: {rendered}"
            );
        }
    }
}

#[test]
fn multi_argument_messages_reject_missing_extra_or_duplicate_arguments() {
    let en = resolve("en");
    assert_eq!(
        en.render(&Message::with_text(
            MessageId::FontFallbackBundled,
            "family",
            "F"
        )),
        Err(RenderError::Arguments(MessageId::FontFallbackBundled))
    );
    let extra = Message {
        id: MessageId::FontCheckingFamily,
        args: vec![
            ("family", MessageArg::Text("F".into())),
            ("extra", MessageArg::Text("E".into())),
        ],
    };
    assert!(en.render(&extra).is_err());
    let duplicate = Message {
        id: MessageId::FontFallbackBundled,
        args: vec![
            ("family", MessageArg::Text("F".into())),
            ("family", MessageArg::Text("F".into())),
        ],
    };
    assert!(en.render(&duplicate).is_err());
    let wrong_kind = Message {
        id: MessageId::FontCheckingFamily,
        args: vec![("family", MessageArg::Count(1))],
    };
    assert!(en.render(&wrong_kind).is_err());
}
