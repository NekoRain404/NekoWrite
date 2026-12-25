//! TeX close prompt: shared selectors and Cancel/Discard only. Save and
//! save-copy controls, reasons and feedback are not rendered.

use nekooffice_docs::CloseDecision;
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::{element::desktop::WindowRef, prelude::*};

use crate::selector::text_for;

use super::{BORDER, NoteUi, PANEL, PromptView, TEXT, TabTitleKind};

type Snapshot = crate::snapshot::LocaleSnapshot;

fn title_message(
    snapshot: &Snapshot,
    window: bool,
    display_number: u64,
    title_kind: TabTitleKind,
    literal_title: &str,
) -> Message {
    let display = display_number.to_string();
    let title = match title_kind {
        TabTitleKind::TexUntitled => text_for(snapshot, Message::new(MessageId::TexTabTitle)),
        TabTitleKind::Literal => literal_title.to_owned(),
    };
    let id = if window {
        MessageId::NoteCloseWindowTitle
    } else {
        MessageId::NoteCloseTabTitle
    };
    Message::with_texts(
        id,
        &[("display", display.as_str()), ("title", title.as_str())],
    )
}

fn title_text(snapshot: &Snapshot, prompt: &PromptView) -> String {
    text_for(
        snapshot,
        title_message(
            snapshot,
            prompt.window,
            prompt.display,
            prompt.title_kind,
            &prompt.title,
        ),
    )
}

fn discard_disabled(
    snapshot: &Snapshot,
    window: bool,
    display: u64,
    title_kind: TabTitleKind,
    literal_title: &str,
    busy: bool,
) -> bool {
    snapshot
        .render(&title_message(
            snapshot,
            window,
            display,
            title_kind,
            literal_title,
        ))
        .is_err()
        || busy
}

fn cancel_disabled(busy: bool) -> bool {
    busy
}

fn prompt_button(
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
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &snapshot.get(),
                Message::new(label),
            )))
        })
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || text_for(&snapshot.get(), Message::new(label)))
                .text_size(px(12.0))
                .text_color(TEXT),
        )
}

pub(super) fn prompt_box(
    prompt: ReadSignal<PromptView>,
    note: NoteUi,
    win: WindowRef,
) -> AnyElement {
    let captured = prompt.get_untracked();
    let token = captured.token;
    let window = captured.window;
    let snapshot = note.locale_snapshot;
    let title_label = captured.clone();
    let title_text_copy = captured.clone();
    let ready_snapshot = snapshot;
    let ready_prompt = title_text_copy.clone();
    let discard_win = win.clone();
    let cancel_win = win;
    view()
        .test_id("note-close-prompt")
        .label(move || SharedString::from(title_text(&snapshot.get(), &title_label)))
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || title_text(&snapshot.get(), &title_text_copy))
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("note-close-prompt-title"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(prompt_button(
                    note,
                    "note-close-discard",
                    MessageId::NoteCloseDiscard,
                    move || {
                        discard_disabled(
                            &ready_snapshot.get(),
                            ready_prompt.window,
                            ready_prompt.display,
                            ready_prompt.title_kind,
                            &ready_prompt.title,
                            note.prompt_copy_buttons_disabled(),
                        )
                    },
                    move || {
                        note.answer_prompt(token, CloseDecision::Discard, window, &discard_win);
                    },
                ))
                .child(prompt_button(
                    note,
                    "note-close-cancel",
                    MessageId::NoteCloseCancel,
                    move || cancel_disabled(note.prompt_copy_buttons_disabled()),
                    move || {
                        note.answer_prompt(token, CloseDecision::Cancel, window, &cancel_win);
                    },
                )),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::LocaleGeneration;
    use nekooffice_localization::{
        Catalog, CatalogSet, Diagnostic, LanguageTag, MessageId, RawMessage,
    };

    fn missing_close_title_snapshot() -> Snapshot {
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
        Snapshot::from_resolved(
            LocaleGeneration::initial(),
            nekooffice_localization::LocalePreference::System,
            resolved,
        )
    }

    #[test]
    fn missing_tex_close_title_keeps_only_cancel_safe_and_enabled() {
        let snapshot = missing_close_title_snapshot();
        assert_eq!(
            text_for(
                &snapshot,
                title_message(&snapshot, false, 1, TabTitleKind::TexUntitled, "")
            ),
            "[unavailable]"
        );
        assert!(discard_disabled(
            &snapshot,
            false,
            1,
            TabTitleKind::TexUntitled,
            "",
            false
        ));
        assert!(!cancel_disabled(false));
        assert!(cancel_disabled(true));
    }
}
