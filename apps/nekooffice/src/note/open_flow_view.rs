//! Home shell and open-feedback view builders.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::open_disk::{OpenKind, OpenPhase};
use super::{BORDER, MUTED, NoteKind, NoteUi, PANEL, TEXT};
use crate::selector::text_for;
fn localized_action_button(
    note: NoteUi,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(label)))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}
pub(crate) fn home_section(note: NoteUi) -> impl IntoElement {
    let (md, mdx, open_disk) = (note, note, note);
    let actions = view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(8.0))
        .disabled(move || note.home_actions_disabled())
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::NoteHomeMarkdownNotice),
                )
            })
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("note-home-notice"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .w_full()
                .min_w(px(0.0))
                .gap(px(8.0))
                .child(
                    button()
                        .test_id("note-home-new-md")
                        .element_ref(&note.home_new_md_ref)
                        .on_press(move || md.new_note(NoteKind::Md))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || {
                                text_for(
                                    &md.locale_snapshot.get(),
                                    Message::new(MessageId::HomeNewMd),
                                )
                            })
                            .text_size(px(13.0))
                            .text_color(TEXT),
                        ),
                )
                .child(localized_action_button(
                    note,
                    "note-home-new-mdx",
                    MessageId::HomeNewMdx,
                    move || {
                        mdx.new_note(NoteKind::Mdx);
                    },
                ))
                .child(super::tex_home::new_latex_button(note)),
        )
        .child(crate::trash::trash_button(note))
        .child(when(
            move || note.trash_open.get(),
            move || crate::trash::trash_panel(note),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .w_full()
                .min_w(px(0.0))
                .gap(px(8.0))
                .child(localized_action_button(
                    note,
                    "note-home-open-disk-file",
                    MessageId::HomeOpenDiskFile,
                    move || {
                        open_disk.begin_open_disk_pick();
                    },
                ))
                .child(localized_action_button(
                    note,
                    "note-home-open-file",
                    MessageId::NoteOpenMemoryLabel,
                    move || {
                        note.begin_open_pick();
                    },
                ))
                .child(super::writer_open_home::open_writer_button(note)),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .w_full()
                .min_w(px(0.0))
                .gap(px(8.0))
                .child(super::tex_open_home::open_latex_button(note))
                .child(super::tex_open_home::open_latex_folder_button(note)),
        )
        .child(when(
            move || {
                note.open_pending.get()
                    && matches!(
                        note.open_phase.get(),
                        OpenPhase::ReadingDisk
                            | OpenPhase::ReadingProject
                            | OpenPhase::ReadingWriter
                    )
            },
            move || {
                view().child(
                    text(move || match note.open_kind.get() {
                        Some(OpenKind::WriterFile) => super::writer_open_home::reading_text(note),
                        _ => super::tex_open_home::reading_text(note),
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(MUTED)
                    .test_id("note-open-reading"),
                )
            },
        ))
        .child(when(
            move || note.open_pending.get() && note.open_phase.get() == OpenPhase::DialogPending,
            move || {
                view().child(
                    text(move || match note.open_kind.get() {
                        Some(OpenKind::WriterFile) => super::writer_open_home::pending_text(note),
                        _ => super::tex_open_home::pending_text(note),
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(MUTED)
                    .test_id("note-open-pending"),
                )
            },
        ))
        .child(when(
            move || note.open_status.get().is_some(),
            move || {
                view().child(
                    text(move || {
                        note.open_status
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-open-status"),
                )
            },
        ))
        .child(when(
            move || note.open_error.get().is_some(),
            move || {
                view().child(
                    text(move || {
                        note.open_error
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-open-error"),
                )
            },
        ))
        .child(when(
            move || note.new_failed.get(),
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteNewFailed),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-new-failed"),
                )
            },
        ));
    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(8.0))
        .child(actions)
        .when_some(note.engine_startup, move |view, ui| {
            view.child(crate::engine_startup::home_panel(ui, note.locale_snapshot))
        })
}

pub(crate) fn templates_notice(note: NoteUi) -> impl IntoElement {
    view().child(
        text(move || {
            text_for(
                &note.locale_snapshot.get(),
                Message::new(MessageId::NoteTemplatesNotice),
            )
        })
        .min_w(px(0.0))
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(MUTED)
        .test_id("note-templates-notice"),
    )
}
