//! Locale-aware tab labels. The Workspace keeps the canonical English title;
//! TeX labels always render the current locale's TexTabTitle instead.

use nekooffice_localization::{Message, MessageId};

use crate::selector::text_for;
use crate::snapshot::LocaleSnapshot;

use super::{TabTitleKind, TabView};

pub(super) fn resolve_title(
    snapshot: &LocaleSnapshot,
    title_kind: TabTitleKind,
    literal: &str,
) -> String {
    match title_kind {
        TabTitleKind::Literal => literal.to_owned(),
        TabTitleKind::TexUntitled => text_for(snapshot, Message::new(MessageId::TexTabTitle)),
        TabTitleKind::NoteUntitledMd => text_for(snapshot, Message::new(MessageId::NoteUntitledMd)),
        TabTitleKind::NoteUntitledMdx => {
            text_for(snapshot, Message::new(MessageId::NoteUntitledMdx))
        }
    }
}

pub(super) fn title(snapshot: &LocaleSnapshot, tab: &TabView) -> String {
    resolve_title(snapshot, tab.title_kind, &tab.title)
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
