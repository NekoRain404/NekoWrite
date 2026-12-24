//! Snapshot the currently open Markdown tabs for in-memory search.

use nekooffice_docs::WriterFormat;

use super::note_search::SearchTab;
use super::note_session::NoteSession;

impl NoteSession {
    /// Current open MD/MDX tabs in tab order with their escaped display title
    /// and accepted in-memory assembled source; no disk, index or preedit.
    pub fn search_tabs(&self) -> Vec<SearchTab> {
        self.workspace
            .tabs()
            .into_iter()
            .filter_map(|snapshot| {
                if !matches!(
                    snapshot.format.writer(),
                    Some(WriterFormat::Md | WriterFormat::Mdx)
                ) {
                    return None;
                }
                let tab = self.tabs.get(&snapshot.open)?;
                Some(SearchTab {
                    open: snapshot.open,
                    display: tab.display,
                    title: snapshot.title,
                    body: tab.source.assembled(),
                })
            })
            .collect()
    }
}
