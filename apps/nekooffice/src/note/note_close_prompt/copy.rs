//! Localized close-prompt copy and failure policy. Titles are critical
//! messages; missing titles keep Cancel available so a prompt cannot trap the
//! user, while Save a copy and Discard are suppressed.

use nekooffice_docs::CloseDecision;
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::note::note_tabs_tex::resolve_title;
use crate::note::{BORDER, NoteUi, PANEL, TEXT, TabTitleKind};
use crate::selector::text_for;
use crate::snapshot::LocaleSnapshot;

#[derive(Clone)]
pub(super) struct PromptTitle {
    pub(super) window: bool,
    pub(super) display: u64,
    pub(super) title: String,
    pub(super) title_kind: TabTitleKind,
}

fn title_message(snapshot: &LocaleSnapshot, copy: &PromptTitle) -> Message {
    let display = copy.display.to_string();
    let title = resolve_title(snapshot, copy.title_kind, &copy.title);
    let id = if copy.window {
        MessageId::NoteCloseWindowTitle
    } else {
        MessageId::NoteCloseTabTitle
    };
    Message::with_texts(
        id,
        &[("display", display.as_str()), ("title", title.as_str())],
    )
}

pub(super) fn title_text(snapshot: &LocaleSnapshot, copy: &PromptTitle) -> String {
    text_for(snapshot, title_message(snapshot, copy))
}

pub(super) fn title_available(snapshot: &LocaleSnapshot, copy: &PromptTitle) -> bool {
    snapshot.render(&title_message(snapshot, copy)).is_ok()
}

pub(super) fn button_text(snapshot: &LocaleSnapshot, id: MessageId) -> String {
    text_for(snapshot, Message::new(id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PromptChoice {
    SaveCopy,
    Discard,
    Cancel,
}

impl PromptChoice {
    pub(super) const fn enabled(self, title_ready: bool, busy: bool) -> bool {
        if busy {
            return false;
        }
        match self {
            Self::SaveCopy | Self::Discard => title_ready,
            Self::Cancel => true,
        }
    }

    pub(super) const fn decision(self) -> Option<CloseDecision> {
        match self {
            Self::SaveCopy => None,
            Self::Discard => Some(CloseDecision::Discard),
            Self::Cancel => Some(CloseDecision::Cancel),
        }
    }
}

pub(super) fn prompt_button(
    note: NoteUi,
    test_id: &'static str,
    label: MessageId,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    button()
        .test_id(test_id)
        .disabled(disabled)
        .accessibility_label(move || Some(SharedString::from(button_text(&snapshot.get(), label))))
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || button_text(&snapshot.get(), label))
                .text_size(px(12.0))
                .text_color(TEXT),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::LocaleGeneration;
    use nekooffice_localization::builtin::builtin_catalogs;
    use nekooffice_localization::{
        Catalog, CatalogSet, Diagnostic, LanguageTag, MessageId, RawMessage,
    };

    #[test]
    fn missing_title_shows_placeholder_and_keeps_only_cancel_enabled() {
        let locale = LanguageTag::parse("en").unwrap();
        let entries: Vec<RawMessage> = MessageId::ALL
            .iter()
            .copied()
            .filter(|id| id.critical() && *id != MessageId::NoteCloseTabTitle)
            .map(|id| {
                let text = if id.argument_names().is_empty() {
                    "x".to_owned()
                } else {
                    id.argument_names()
                        .iter()
                        .map(|name| format!("{{{name}}}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                RawMessage::plain(id, Box::leak(text.into_boxed_str()))
            })
            .collect();
        let set =
            CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
        let resolved = set
            .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
            .unwrap();
        assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
            diagnostic,
            Diagnostic::MissingMessage {
                id: MessageId::NoteCloseTabTitle,
                ..
            }
        )));
        let snapshot = LocaleSnapshot::from_resolved(
            LocaleGeneration::initial(),
            nekooffice_localization::LocalePreference::System,
            resolved,
        );
        let copy = PromptTitle {
            window: false,
            display: 1,
            title: "draft".to_owned(),
            title_kind: TabTitleKind::Literal,
        };
        assert!(!title_available(&snapshot, &copy));
        assert_eq!(title_text(&snapshot, &copy), "[unavailable]");
        assert_eq!(
            button_text(&snapshot, MessageId::NoteCloseCancel),
            "[unavailable]"
        );
        assert!(!PromptChoice::SaveCopy.enabled(false, false));
        assert!(!PromptChoice::Discard.enabled(false, false));
        assert!(PromptChoice::Cancel.enabled(false, false));
        assert_eq!(PromptChoice::Cancel.decision(), Some(CloseDecision::Cancel));
        assert_eq!(
            PromptChoice::Discard.decision(),
            Some(CloseDecision::Discard)
        );
        assert_eq!(PromptChoice::SaveCopy.decision(), None);
        for choice in [
            PromptChoice::SaveCopy,
            PromptChoice::Discard,
            PromptChoice::Cancel,
        ] {
            assert!(!choice.enabled(true, true));
        }
        assert!(PromptChoice::SaveCopy.enabled(true, false));
    }

    #[test]
    fn missing_default_title_shows_placeholder_in_prompt_and_keeps_actions_available() {
        let locale = LanguageTag::parse("en").unwrap();
        let entries = [
            RawMessage::plain(
                MessageId::NoteCloseTabTitle,
                "Close #{display} {title}? Unsaved changes will be lost when this tab closes.",
            ),
            RawMessage::plain(
                MessageId::NoteCloseWindowTitle,
                "Close window with unsaved changes in #{display} {title}?",
            ),
        ];
        let set =
            CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
        let resolved = set
            .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
            .unwrap();
        let snapshot = LocaleSnapshot::from_resolved(
            LocaleGeneration::initial(),
            nekooffice_localization::LocalePreference::System,
            resolved,
        );
        let copy = PromptTitle {
            window: false,
            display: 1,
            title: "Untitled MD".to_owned(),
            title_kind: TabTitleKind::NoteUntitledMd,
        };
        assert!(title_available(&snapshot, &copy));
        assert_eq!(
            title_text(&snapshot, &copy),
            "Close #1 [unavailable]? Unsaved changes will be lost when this tab closes."
        );
        assert!(PromptChoice::SaveCopy.enabled(true, false));
        assert!(PromptChoice::Discard.enabled(true, false));
        assert!(PromptChoice::Cancel.enabled(true, false));
    }

    #[test]
    fn builtin_titles_render_all_six_locales() {
        let set = builtin_catalogs().unwrap();
        let copy = PromptTitle {
            window: false,
            display: 2,
            title: "n".to_owned(),
            title_kind: TabTitleKind::Literal,
        };
        for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            let snapshot = LocaleSnapshot::from_resolved(
                LocaleGeneration::initial(),
                nekooffice_localization::LocalePreference::System,
                resolved,
            );
            assert!(title_available(&snapshot, &copy), "{locale}");
            assert!(!title_text(&snapshot, &copy).is_empty(), "{locale}");
        }
    }
}
