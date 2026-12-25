//! Home entry and pending copy for the native LaTeX memory-copy picker.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::open_disk::OpenKind;
use super::{BORDER, NoteUi, PANEL, TEXT};

pub(crate) fn open_latex_button(note: NoteUi) -> impl IntoElement {
    let open = note;
    button()
        .test_id("note-home-open-latex")
        .on_press(move || open.begin_open_tex_pick())
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::HomeOpenLatex),
                )
            })
            .text_size(px(13.0))
            .text_color(TEXT),
        )
}

pub(crate) fn pending_text(note: NoteUi) -> String {
    let id = match note.open_kind.get() {
        Some(OpenKind::TexFile) => MessageId::TexOpenPending,
        Some(OpenKind::TexFolder) => MessageId::TexProjectPending,
        _ => MessageId::NoteOpenPending,
    };
    text_for(&note.locale_snapshot.get(), Message::new(id))
}

pub(crate) fn open_latex_folder_button(note: NoteUi) -> impl IntoElement {
    let open = note;
    button()
        .test_id("note-home-open-latex-folder")
        .on_press(move || open.begin_open_tex_folder())
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::HomeOpenLatexFolder),
                )
            })
            .text_size(px(13.0))
            .text_color(TEXT),
        )
}

pub(crate) fn reading_text(note: NoteUi) -> String {
    let id = if note.open_kind.get() == Some(OpenKind::TexFolder) {
        MessageId::TexProjectReading
    } else {
        MessageId::NoteOpenReading
    };
    text_for(&note.locale_snapshot.get(), Message::new(id))
}
