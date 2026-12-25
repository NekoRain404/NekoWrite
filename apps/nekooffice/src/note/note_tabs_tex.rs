//! Locale-aware tab labels. The Workspace keeps the canonical English title;
//! TeX labels always render the current locale's TexTabTitle instead.

use nekooffice_localization::{Message, MessageId};

use crate::selector::text_for;
use crate::snapshot::LocaleSnapshot;

use super::{TabKind, TabTitleKind, TabView};

pub(super) fn title(snapshot: &LocaleSnapshot, tab: &TabView) -> String {
    match (tab.kind, tab.title_kind) {
        (TabKind::Tex, TabTitleKind::TexUntitled) => {
            text_for(snapshot, Message::new(MessageId::TexTabTitle))
        }
        _ => tab.title.clone(),
    }
}

pub(super) fn label(snapshot: &LocaleSnapshot, tab: &TabView) -> String {
    let mut label = format!("#{} {}", tab.display, title(snapshot, tab));
    if tab.dirty {
        label.push_str(" •");
    }
    if tab.reconciling {
        label.push_str(" ?");
    }
    if tab.input_pending {
        label.push('…');
    }
    label
}

pub(super) fn close_label(snapshot: &LocaleSnapshot, tab: &TabView) -> String {
    let display = tab.display.to_string();
    let title = title(snapshot, tab);
    text_for(
        snapshot,
        Message::with_texts(
            MessageId::NoteTabCloseLabel,
            &[("display", display.as_str()), ("title", title.as_str())],
        ),
    )
}
