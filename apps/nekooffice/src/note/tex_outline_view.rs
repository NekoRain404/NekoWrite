//! Outline toggle, scrollable panel and jumpable entry rows.

use super::{BORDER, NoteUi, PANEL, TEXT};
use crate::selector::text_for;
use nekooffice_docs::{OpenId, Revision};
use nekooffice_localization::{Message, MessageId};
use nekooffice_tex::OutlineEntry;
use nsh_base::button;
use nsh_core::prelude::*;
fn toggle_copy(note: NoteUi) -> String {
    let snapshot = note.locale_snapshot.get();
    text_for(&snapshot, Message::new(MessageId::TexOutlineToggle))
}
pub(crate) fn outline_section(note: NoteUi) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_shrink(1.0)
        .child(toggle(note))
        .child(when(
            move || note.tex_outline.with(|ui| ui.open.get()),
            move || panel(note),
        ))
}
fn toggle(note: NoteUi) -> impl IntoElement {
    button()
        .flex_shrink(0.0)
        .min_w(px(0.0))
        .test_id("tex-outline-toggle")
        .accessibility_label(move || Some(SharedString::from(toggle_copy(note))))
        .on_press(move || note.tex_outline_toggle())
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || toggle_copy(note))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT),
        )
}
fn panel(note: NoteUi) -> impl IntoElement {
    scroll()
        .test_id("tex-outline-panel")
        .label(move || SharedString::from(toggle_copy(note)))
        .w_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .max_h(px(160.0))
        .flex_shrink(1.0)
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(dynamic(move || -> AnyElement { panel_body(note) }))
}
fn panel_body(note: NoteUi) -> AnyElement {
    let snapshot = note.locale_snapshot.get();
    let mut list = view()
        .flex_col()
        .gap(px(2.0))
        .w_full()
        .min_w(px(0.0))
        .p(px(6.0));
    let Some(cache) = note.tex_outline.with(|ui| ui.cache.get()) else {
        return list.into_element();
    };
    let open = cache.open;
    let revision = cache.revision;
    let outline = cache.outline;
    if outline.entries.is_empty() {
        return list
            .child(
                text(text_for(
                    &snapshot,
                    Message::new(MessageId::TexOutlineEmpty),
                ))
                .w_full()
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("tex-outline-empty"),
            )
            .into_element();
    }
    let truncated = outline.truncated;
    for (index, entry) in outline.entries.into_iter().enumerate() {
        list = list.child(entry_row(note, open, revision, index, entry));
    }
    if truncated {
        list = list.child(
            text(text_for(
                &snapshot,
                Message::new(MessageId::TexOutlineTruncated),
            ))
            .w_full()
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id("tex-outline-truncated"),
        );
    }
    list.into_element()
}
fn entry_row(
    note: NoteUi,
    open: OpenId,
    revision: Revision,
    index: usize,
    entry: OutlineEntry,
) -> impl IntoElement {
    let kind = entry.kind;
    let start = entry.start_utf16;
    let label = entry.label;
    let accessible = label.clone();
    let action = note;
    view()
        .w_full()
        .min_w(px(0.0))
        .pl(px(f32::from(kind.depth()) * 12.0))
        .child(
            button()
                .test_id(&format!("tex-outline-item-{index}"))
                .accessibility_label(move || SharedString::from(accessible.clone()))
                .disabled(move || action.tex_outline_items_disabled())
                .on_press(move || action.tex_outline_jump(open, revision, index, kind, start))
                .w_full()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(BORDER)
                .bg(PANEL)
                .child(
                    text(label)
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT),
                ),
        )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::tex_outline::test_support::{missing_note, preset};
    use nsh_core::element::{Root, input};
    use nsh_engine::{EngineConfig, Environment, Os, Points, Size};
    use nsh_testing::Headless;
    const EDITOR: &str = "id:tex-outline-probe-editor";
    fn name(app: &Headless, id: &str) -> String {
        let found = app.screen().accessibility(Some(id)).expect("sel");
        found.expect("node").name
    }
    #[component]
    fn MissingProbe() -> impl IntoElement {
        let note = missing_note();
        preset(&note);
        nsh_core::element::desktop::window()
            .id("missing-probe")
            .title("missing probe")
            .content(move || {
                view().flex_col().child(outline_section(note)).child(
                    input()
                        .test_id("tex-outline-probe-editor")
                        .element_ref(&note.editor_ref)
                        .value(move || "tail".to_owned()),
                )
            })
    }
    #[test]
    fn missing_catalog_view_and_jump_still_work() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<MissingProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:tex-outline-toggle")?;
        assert_eq!(name(&app, "id:tex-outline-toggle"), "[unavailable]");
        assert_eq!(name(&app, "id:tex-outline-panel"), "[unavailable]");
        assert_eq!(name(&app, "id:tex-outline-truncated"), "[unavailable]");
        app.press("id:tex-outline-item-0")?;
        app.paste(EDITOR, &nsh_core::PasteEvent::new("|"))?;
        assert_eq!(app.screen().input_field_text(EDITOR)?, Some("|tail"));
        app.press("id:tex-outline-toggle")?;
        app.wait_for_gone("id:tex-outline-panel", std::time::Duration::from_secs(2))?;
        app.press("id:tex-outline-toggle")?;
        app.wait_for("id:tex-outline-panel")?;
        assert_eq!(name(&app, "id:tex-outline-empty"), "[unavailable]");
        Ok(())
    }
}
