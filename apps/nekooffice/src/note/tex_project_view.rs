//! Confirm panel (render outside the Home disabled subtree) and the read-only
//! project tree panel shown on a project TeX tab.

use nekooffice_docs::OpenId;
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::tex_project::{TexProjectBaselineView, TexProjectRow};
use super::{ActiveTexView, BORDER, NoteUi, PANEL, TEXT};

fn copy(note: NoteUi, id: MessageId) -> String {
    text_for(&note.locale_snapshot.get(), Message::new(id))
}

fn tree_rows(
    note: NoteUi,
    rows: Vec<TexProjectRow>,
    row_prefix: &'static str,
    interactive: Option<(OpenId, TexProjectBaselineView)>,
) -> AnyElement {
    let mut list = view()
        .flex_col()
        .gap(px(2.0))
        .w_full()
        .min_w(px(0.0))
        .p(px(6.0));
    for (index, row) in rows.into_iter().enumerate() {
        let depth = row.depth();
        let name = row.name().to_owned();
        let test_id = format!("{row_prefix}{index}");
        let relative = row.relative().cloned();
        let child = if let (Some(relative), Some((origin_open, project))) =
            (relative, interactive.clone())
        {
            let accessible = name.clone();
            let press_note = note;
            button()
                .w_full()
                .min_w(px(0.0))
                .pl(px(f32::from(depth) * 12.0))
                .pr(px(4.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .test_id(&test_id)
                .accessibility_label(move || Some(SharedString::from(accessible.clone())))
                .disabled(move || press_note.tex_project_member_pending())
                .on_press(move || {
                    press_note.activate_tex_project_member_row(
                        origin_open,
                        project.clone(),
                        relative.clone(),
                    );
                })
                .child(
                    text(name)
                        .w_full()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT),
                )
                .into_element()
        } else {
            let accessible = name.clone();
            view()
                .w_full()
                .min_w(px(0.0))
                .pl(px(f32::from(depth) * 12.0))
                .test_id(&test_id)
                .label(move || SharedString::from(accessible.clone()))
                .child(
                    text(name)
                        .w_full()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT),
                )
                .into_element()
        };
        list = list.child(child);
    }
    list.into_element()
}

pub(crate) fn confirm_panel(note: NoteUi) -> AnyElement {
    let Some(baseline) = note.tex_project.with(|ui| ui.baseline()) else {
        return view().into_element();
    };
    let main_display = baseline.main_display().to_owned();
    let rows = baseline.rows().to_vec();
    let truncated = baseline.truncated();
    let mut body = tree_rows(note, rows, "tex-project-row-", None);
    if truncated {
        body = view()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .min_w(px(0.0))
            .child(body)
            .child(
                text(move || copy(note, MessageId::TexProjectTreeTruncated))
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-project-truncated"),
            )
            .into_element();
    }
    view()
        .test_id("tex-project-confirm-panel")
        .label(move || SharedString::from(copy(note, MessageId::TexProjectConfirmTitle)))
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .min_w(px(0.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || copy(note, MessageId::TexProjectConfirmTitle))
                .text_size(px(14.0))
                .text_color(TEXT)
                .test_id("tex-project-confirm-title"),
        )
        .child(
            text(move || copy(note, MessageId::TexProjectMainLabel))
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("tex-project-main-label"),
        )
        .child(
            text(main_display)
                .w_full()
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("tex-project-main"),
        )
        .child(
            text(move || copy(note, MessageId::TexProjectTreeLabel))
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("tex-project-tree-label"),
        )
        .child(
            scroll()
                .test_id("tex-project-tree")
                .label(move || SharedString::from(copy(note, MessageId::TexProjectTreeLabel)))
                .w_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .max_h(px(160.0))
                .flex_shrink(1.0)
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .bg(PANEL)
                .child(body),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .min_w(px(0.0))
                .child(
                    button()
                        .test_id("tex-project-cancel")
                        .disabled(move || !note.tex_project_confirm_ready())
                        .accessibility_label(move || {
                            Some(SharedString::from(copy(note, MessageId::NoteCloseCancel)))
                        })
                        .on_press(move || note.cancel_tex_project())
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || copy(note, MessageId::NoteCloseCancel))
                                .whitespace_normal()
                                .text_size(px(12.0))
                                .text_color(TEXT),
                        ),
                )
                .child(
                    button()
                        .test_id("tex-project-confirm")
                        .disabled(move || !note.tex_project_confirm_ready())
                        .accessibility_label(move || {
                            Some(SharedString::from(copy(note, MessageId::TexProjectConfirm)))
                        })
                        .on_press(move || note.confirm_tex_project())
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || copy(note, MessageId::TexProjectConfirm))
                                .whitespace_normal()
                                .text_size(px(12.0))
                                .text_color(TEXT),
                        ),
                ),
        )
        .into_element()
}

pub(crate) fn member_error_line(note: NoteUi, open: OpenId) -> AnyElement {
    when(
        move || note.tex_project_member_error_text(open).is_some(),
        move || {
            view().w_full().min_w(px(0.0)).child(
                text(move || note.tex_project_member_error_text(open).unwrap_or_default())
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-project-member-error"),
            )
        },
    )
    .into_element()
}

pub(crate) fn tab_panel(note: NoteUi, doc: ReadSignal<(ActiveTexView, u64)>) -> AnyElement {
    when(
        move || doc.get().0.project.is_some(),
        move || tab_panel_body(note, doc),
    )
    .into_element()
}

fn tab_panel_body(note: NoteUi, doc: ReadSignal<(ActiveTexView, u64)>) -> AnyElement {
    let active = doc.get_untracked().0;
    let open = active.open;
    let Some(baseline) = active.project else {
        return view().into_element();
    };
    let main_display = baseline.main_display().to_owned();
    let rows = baseline.rows().to_vec();
    let truncated = baseline.truncated();
    let interactive = (!truncated).then(|| (open, baseline.clone()));
    let mut body = tree_rows(note, rows, "tex-project-panel-row-", interactive);
    if truncated {
        body = view()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .min_w(px(0.0))
            .child(body)
            .child(
                text(move || copy(note, MessageId::TexProjectTreeTruncated))
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-project-panel-truncated"),
            )
            .into_element();
    }
    view()
        .test_id("tex-project-panel")
        .label(move || SharedString::from(copy(note, MessageId::TexProjectTreeLabel)))
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_shrink(1.0)
        .child(when(
            move || note.tex_project_member_reading(open),
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::TexProjectMemberReading),
                        )
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-project-member-status"),
                )
            },
        ))
        .child(member_error_line(note, open))
        .child(
            text(move || copy(note, MessageId::TexProjectTreeLabel))
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("tex-project-panel-label"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .w_full()
                .min_w(px(0.0))
                .child(
                    text(move || copy(note, MessageId::TexProjectMainLabel))
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("tex-project-panel-main-label"),
                )
                .child(
                    text(main_display)
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("tex-project-panel-main"),
                ),
        )
        .child(
            scroll()
                .test_id("tex-project-panel-tree")
                .label(move || SharedString::from(copy(note, MessageId::TexProjectTreeLabel)))
                .w_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .max_h(px(120.0))
                .flex_shrink(1.0)
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .bg(PANEL)
                .child(body),
        )
        .into_element()
}
