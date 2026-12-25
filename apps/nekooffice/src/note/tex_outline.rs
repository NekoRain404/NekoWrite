//! Reactive TeX outline cache and cursor jump guard: derived UI state only.

use super::{ActiveTexView, NoteUi};
use nekooffice_docs::{OpenId, Revision};
use nekooffice_tex::{OutlineKind, TexOutline, outline};
use nsh_core::prelude::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexOutlineCache {
    pub(crate) open: OpenId,
    pub(crate) revision: Revision,
    pub(crate) outline: TexOutline,
}
#[derive(Clone, Copy)]
pub(crate) struct TexOutlineUi {
    pub(crate) open: Signal<bool>,
    pub(crate) cache: Signal<Option<TexOutlineCache>>,
    pub(crate) last_open: Stored<Option<OpenId>>,
}
#[derive(Clone, Default)]
struct OutlineState {
    last_open: Option<OpenId>,
    open: bool,
    cache: Option<TexOutlineCache>,
}
impl OutlineState {
    fn sync(&mut self, active: Option<&ActiveTexView>) {
        let active_open = active.map(|doc| doc.open);
        if self.last_open != active_open {
            self.last_open = active_open;
            self.open = false;
            self.cache = None;
            return;
        }
        let Some(active) = active.filter(|_| self.open) else {
            self.cache = None;
            return;
        };
        let (open, rev) = (active.open, active.revision);
        if self
            .cache
            .as_ref()
            .is_some_and(|c| (c.open, c.revision) == (open, rev))
        {
            return;
        }
        self.cache = Some(cache_for(active));
    }
    fn toggle(&mut self, active: Option<&ActiveTexView>) {
        let open_id = active.map(|doc| doc.open);
        if active.is_none() || self.last_open != open_id {
            self.last_open = open_id;
            self.open = false;
            self.cache = None;
            return;
        }
        self.open = !self.open;
        self.sync(active);
    }
}
impl TexOutlineUi {
    pub(crate) fn new() -> Self {
        Self {
            open: signal(false),
            cache: signal(None),
            last_open: stored(None),
        }
    }
    fn read(&self) -> OutlineState {
        OutlineState {
            last_open: self.last_open.get(),
            open: self.open.get_untracked(),
            cache: self.cache.get_untracked(),
        }
    }
    fn apply(&self, change: impl FnOnce(&mut OutlineState)) {
        let mut state = self.read();
        change(&mut state);
        self.last_open.replace(state.last_open);
        self.open.set(state.open);
        self.cache.set(state.cache);
    }
    /// Reset on active-tab change, scan only while open, reuse an unchanged revision.
    pub(crate) fn sync(&self, active: Option<&ActiveTexView>) {
        self.apply(|state| state.sync(active));
    }
    fn toggle(&self, active: Option<&ActiveTexView>) {
        self.apply(|state| state.toggle(active));
    }
}
fn cache_for(active: &ActiveTexView) -> TexOutlineCache {
    TexOutlineCache {
        open: active.open,
        revision: active.revision,
        outline: outline(&active.text),
    }
}
type JumpKey = (OpenId, Revision, usize, OutlineKind, u32);
fn jump_target(
    active: Option<&ActiveTexView>,
    prompt_live: bool,
    state: &OutlineState,
    (open_id, revision, index, expected_kind, expected_start): JumpKey,
) -> Option<u32> {
    let active = active?;
    let matches = active.open == open_id
        && active.revision == revision
        && !prompt_live
        && !active.input_pending
        && state.open;
    if !matches {
        return None;
    }
    let cache = state
        .cache
        .as_ref()
        .filter(|cache| cache.open == open_id && cache.revision == revision)?;
    let entry = cache.outline.entries.get(index)?;
    (entry.kind == expected_kind && entry.start_utf16 == expected_start)
        .then_some(entry.start_utf16)
}
impl NoteUi {
    pub(crate) fn tex_outline_toggle(&self) {
        let active = self.view.get_untracked().active_tex;
        self.tex_outline.with(|ui| ui.toggle(active.as_ref()));
    }
    /// Disabled while a close prompt is live or IME is composing.
    pub(crate) fn tex_outline_items_disabled(&self) -> bool {
        let view = self.view.get();
        let pending = view.active_tex.as_ref().is_some_and(|d| d.input_pending);
        view.prompt.is_some() || pending
    }
    pub(crate) fn tex_outline_jump(
        &self,
        open_id: OpenId,
        revision: Revision,
        index: usize,
        expected_kind: OutlineKind,
        expected_start: u32,
    ) {
        let view = self.view.get_untracked();
        let prompt_live = view.prompt.is_some();
        let key = (open_id, revision, index, expected_kind, expected_start);
        let target = self.tex_outline.with(|ui| {
            let state = ui.read();
            jump_target(view.active_tex.as_ref(), prompt_live, &state, key)
        });
        let Some(start) = target else {
            return;
        };
        self.editor_ref.focus();
        self.editor_ref.set_selection(start, start);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteSeed, NoteSession};
    impl OutlineState {
        fn j(&self, d: &ActiveTexView, p: bool, i: usize, k: OutlineKind, n: u32) -> Option<u32> {
            jump_target(Some(d), p, self, (d.open, d.revision, i, k, n))
        }
    }
    fn seeded(body: &str) -> (NoteSession, u64, ActiveTexView) {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        let g = session.mount_editor(open).expect("mount");
        session.tex_edit(open, g, None, body).expect("edit");
        let view = session.view().active_tex.expect("active");
        (session, g, view)
    }
    #[test]
    fn state_and_jump_guard() {
        let (mut session, g, d) = seeded("\\section{One}\n\\input{ch}");
        let mut st = OutlineState::default();
        st.sync(Some(&d));
        let mut ok = !st.open && st.cache.is_none() && st.last_open == Some(d.open);
        st.toggle(Some(&d));
        let es = st.cache.as_ref().expect("cache").outline.entries.clone();
        ok &= st.open && es.len() == 2;
        let (a, b) = (&es[0], &es[1]);
        ok &= st.j(&d, false, 0, a.kind, a.start_utf16) == Some(a.start_utf16);
        let ch = OutlineKind::Chapter;
        ok &= st.j(&d, false, 0, ch, a.start_utf16).is_none();
        ok &= st.j(&d, false, 0, a.kind, b.start_utf16).is_none();
        ok &= st.j(&d, false, 9, a.kind, a.start_utf16).is_none();
        let mut stale = d.clone();
        stale.revision = Revision::default();
        ok &= st.j(&stale, false, 0, a.kind, a.start_utf16).is_none();
        ok &= st.j(&d, true, 0, a.kind, a.start_utf16).is_none();
        let mut ime = d.clone();
        ime.input_pending = true;
        ok &= st.j(&ime, false, 0, a.kind, a.start_utf16).is_none();
        let other = session.new_tex().expect("other");
        let mut oa = d.clone();
        oa.open = other;
        ok &= st.j(&oa, false, 0, a.kind, a.start_utf16).is_none();
        let mut closed = st.clone();
        closed.toggle(Some(&d));
        ok &= closed.j(&d, false, 0, a.kind, a.start_utf16).is_none();
        assert!(ok);
        session.activate(d.open).expect("activate");
        let n1 = "\\section{A}\n\\subsection{B}";
        session.tex_edit(d.open, g, None, n1).expect("edit");
        let newer = session.view().active_tex.expect("newer");
        st.sync(Some(&newer));
        assert_eq!(st.cache.as_ref().expect("newer").outline.entries.len(), 2);
        st.toggle(Some(&newer));
        assert!(!st.open && st.cache.is_none());
        let n2 = "\\section{Closed}";
        session.tex_edit(d.open, g, None, n2).expect("edit");
        let cv = session.view().active_tex.expect("closed");
        st.sync(Some(&cv));
        assert!(st.cache.is_none());
        let mut sw = cv.clone();
        sw.open = other;
        st.sync(Some(&sw));
        assert!(!st.open && st.cache.is_none() && st.last_open == Some(other));
        st.sync(None);
        assert!(!st.open && st.cache.is_none() && st.last_open.is_none());
    }
}
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::note::{NoteFilePorts, NoteSeed};
    use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
    use crate::startup_migration::{
        unavailable_existing_file_port as ef, unavailable_selected_file_port as sf,
        unavailable_selected_file_read_port as rf,
    };
    use nekooffice_localization::*;
    pub(crate) fn missing_note() -> NoteUi {
        let ports = NoteFilePorts::new(sf(), ef(), rf());
        let route = signal(crate::route::HOME_ROUTE_ID);
        let ns = NoteSeed::default();
        let n = NoteUi::new(ns, false, 0, signal(false), ports, signal(None), route);
        n.locale_snapshot.set(missing_snapshot());
        n.session.with(|s| s.new_tex()).expect("tex");
        n.sync();
        n
    }
    pub(crate) fn preset(n: &NoteUi) {
        let a = n.view.get_untracked().active_tex.expect("active");
        let mut c = cache_for(&a);
        c.outline = nekooffice_tex::outline("\\section{源文}");
        c.outline.truncated = true;
        n.tex_outline.with(|ui| {
            ui.last_open.replace(Some(a.open));
            ui.open.set(true);
            ui.cache.set(Some(c));
        });
    }
    fn missing_snapshot() -> LocaleSnapshot {
        let en = LanguageTag::parse("en").expect("en");
        let cat = Catalog::new(en.clone(), 1, &[]).expect("cat");
        let set = CatalogSet::from_catalogs(vec![cat]).expect("set");
        let res = set.resolve_system_candidates(&[en]).expect("resolve");
        LocaleSnapshot::from_resolved(LocaleGeneration::initial(), LocalePreference::System, res)
    }
}
