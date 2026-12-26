//! Reactive synchronization from the shared session into the UI handles.

use super::NoteUi;
use super::note_ui::route_for_active;

impl NoteUi {
    pub(crate) fn sync(&self) {
        let (view, route) = self
            .session
            .with(|session| (session.view(), route_for_active(session.active())));
        let body = view
            .active_doc
            .as_ref()
            .map(|doc| doc.body.clone())
            .or_else(|| view.active_tex.as_ref().map(|doc| doc.text.clone()))
            .unwrap_or_default();
        self.tex_outline
            .with(|ui| ui.sync(view.active_tex.as_ref()));
        self.view.set(view);
        #[cfg(test)]
        self.debug_check_outline_published();
        self.current_route.set(route);
        self.editor_text.set(body);
        self.history_error.set(None);
    }
    /// Guards that the outline cache is already consistent with the newly
    /// published view; catches reordering view.set before outline sync.
    #[cfg(test)]
    fn debug_check_outline_published(&self) {
        let view = self.view.get_untracked();
        let cache = self.tex_outline.with(|ui| ui.cache.get_untracked());
        match (view.active_tex.as_ref(), cache) {
            (Some(active), Some(cache)) => assert_eq!(
                (cache.open, cache.revision),
                (active.open, active.revision),
                "outline cache must update before view publication"
            ),
            (None, Some(_)) => panic!("outline cache must clear before Note/Home publication"),
            _ => {}
        }
    }

    pub(crate) fn restore_editor_text(&self) {
        let view = self.view.get_untracked();
        let body = view
            .active_doc
            .map(|doc| doc.body)
            .or_else(|| view.active_tex.map(|doc| doc.text))
            .unwrap_or_default();
        self.editor_text.set(body);
        self.editor_reset
            .update(|reset| *reset = reset.wrapping_add(1));
    }

    pub(crate) fn has_active_document(&self) -> bool {
        let view = self.view.get();
        view.active_doc.is_some() || view.active_tex.is_some() || view.active_writer.is_some()
    }

    pub(crate) fn active_tex_untracked(&self) -> bool {
        self.view.get_untracked().active_tex.is_some()
    }

    pub(crate) fn active_writer_untracked(&self) -> bool {
        self.view.get_untracked().active_writer.is_some()
    }

    pub(crate) fn active_non_note_untracked(&self) -> bool {
        let view = self.view.get_untracked();
        view.active_tex.is_some() || view.active_writer.is_some()
    }
}
#[cfg(test)]
mod tests {
    use crate::note::NoteKind;
    use crate::note::tex_outline::test_support::missing_note;
    use nsh_base::button;
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    use nsh_engine::{EngineConfig, Environment, Os, Points, Size};
    use nsh_testing::Headless;
    #[component]
    fn OrderProbe() -> impl IntoElement {
        let note = missing_note();
        let done = signal(false);
        nsh_core::element::desktop::window()
            .id("order-probe")
            .title("order probe")
            .content(move || {
                view()
                    .flex_col()
                    .child(
                        button()
                            .test_id("order-trigger")
                            .on_press(move || {
                                let a = note.view.get_untracked().active_tex.expect("active");
                                let g = note
                                    .session
                                    .with(|s| s.mount_editor(a.open))
                                    .expect("mount");
                                note.session
                                    .with(|s| s.tex_edit(a.open, g, None, "\\section{One}"))
                                    .expect("edit");
                                note.sync();
                                note.tex_outline_toggle();
                                note.session
                                    .with(|s| {
                                        s.tex_edit(a.open, g, None, "\\section{One}\n\\input{ch}")
                                    })
                                    .expect("edit");
                                note.sync();
                                let _ = note.session.with(|s| s.new_tex()).expect("two");
                                note.sync();
                                note.tex_outline_toggle();
                                let _ = note
                                    .session
                                    .with(|s| s.new_note(NoteKind::Md))
                                    .expect("note");
                                note.sync();
                                done.set(true);
                            })
                            .child("go"),
                    )
                    .child(
                        text(move || if done.get() { "ok" } else { "wait" })
                            .test_id("outline-order-probe"),
                    )
            })
    }
    #[test]
    fn outline_sync_precedes_view_publication() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<OrderProbe>())
        };
        let mut app = Headless::start(config).map_err(|e| e.to_string())?;
        app.wait_for("id:order-trigger")?;
        app.press("id:order-trigger")?;
        app.next_change(std::time::Duration::from_millis(20))?;
        assert_eq!(
            app.screen()
                .accessibility(Some("id:outline-order-probe"))?
                .expect("probe")
                .name,
            "ok"
        );
        Ok(())
    }
}
