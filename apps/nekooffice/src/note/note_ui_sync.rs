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
        self.view.set(view);
        self.current_route.set(route);
        self.editor_text.set(body);
        self.history_error.set(None);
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
        view.active_doc.is_some() || view.active_tex.is_some()
    }

    pub(crate) fn active_tex_untracked(&self) -> bool {
        self.view.get_untracked().active_tex.is_some()
    }
}
