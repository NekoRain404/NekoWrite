//! TeX project baseline rows, authorization context and raw path helpers.
//!
//! Rows carry an activatable `.tex` relative path only for regular UTF-8
//! entries. The root path and identity stay private to the owning tab; Debug
//! output never exposes raw bytes, identity values, names or display paths.

use std::ffi::OsStr;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::Arc;

use nekooffice_migration::escape_inventory_display;
use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectRelativePath, TexProjectRootIdentity, TexProjectRootPath,
    TexProjectTree,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexProjectRow {
    depth: u8,
    name: String,
    kind: TexProjectEntryKind,
    is_main: bool,
    relative: Option<TexProjectRelativePath>,
}

impl TexProjectRow {
    pub(crate) fn new(
        depth: u8,
        name: String,
        kind: TexProjectEntryKind,
        is_main: bool,
        relative: Option<TexProjectRelativePath>,
    ) -> Self {
        Self {
            depth,
            name,
            kind,
            is_main,
            relative,
        }
    }

    pub(crate) fn depth(&self) -> u8 {
        self.depth
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    #[allow(dead_code)]
    pub(crate) fn kind(&self) -> TexProjectEntryKind {
        self.kind
    }

    #[allow(dead_code)]
    pub(crate) fn is_main(&self) -> bool {
        self.is_main
    }

    pub(crate) fn relative(&self) -> Option<&TexProjectRelativePath> {
        self.relative.as_ref()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct TexProjectBaseline {
    rows: Arc<[TexProjectRow]>,
    title: String,
    main_display: String,
    truncated: bool,
    root: TexProjectRootPath,
    root_identity: TexProjectRootIdentity,
}

impl fmt::Debug for TexProjectBaseline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TexProjectBaseline")
            .field("rows", &self.rows.len())
            .field("title_len", &self.title.len())
            .field("main_display_len", &self.main_display.len())
            .field("truncated", &self.truncated)
            .field("root", &self.root)
            .field("root_identity", &self.root_identity)
            .finish()
    }
}

impl TexProjectBaseline {
    pub(crate) fn new(
        rows: Vec<TexProjectRow>,
        title: String,
        main_display: String,
        truncated: bool,
        root: TexProjectRootPath,
        root_identity: TexProjectRootIdentity,
    ) -> Self {
        Self {
            rows: Arc::from(rows),
            title,
            main_display,
            truncated,
            root,
            root_identity,
        }
    }

    pub(crate) fn rows(&self) -> &[TexProjectRow] {
        &self.rows
    }

    #[allow(dead_code)]
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn main_display(&self) -> &str {
        &self.main_display
    }

    pub(crate) fn truncated(&self) -> bool {
        self.truncated
    }

    pub(crate) fn root(&self) -> &TexProjectRootPath {
        &self.root
    }

    pub(crate) fn root_identity(&self) -> TexProjectRootIdentity {
        self.root_identity
    }
}

#[derive(Clone)]
pub(crate) struct TexProjectBaselineView(Arc<TexProjectBaseline>);

impl TexProjectBaselineView {
    pub(crate) fn new(baseline: TexProjectBaseline) -> Self {
        Self(Arc::new(baseline))
    }

    pub(crate) fn rows(&self) -> &[TexProjectRow] {
        self.0.rows()
    }

    #[allow(dead_code)]
    pub(crate) fn title(&self) -> &str {
        self.0.title()
    }

    pub(crate) fn main_display(&self) -> &str {
        self.0.main_display()
    }

    pub(crate) fn truncated(&self) -> bool {
        self.0.truncated()
    }

    pub(crate) fn root(&self) -> &TexProjectRootPath {
        self.0.root()
    }

    pub(crate) fn root_identity(&self) -> TexProjectRootIdentity {
        self.0.root_identity()
    }

    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Whether a relative path names a displayed, regular UTF-8 `.tex` row of
    /// this non-truncated snapshot.
    pub(crate) fn relative_activatable(&self, relative: &TexProjectRelativePath) -> bool {
        !self.0.truncated()
            && self
                .0
                .rows()
                .iter()
                .any(|row| row.relative.as_ref() == Some(relative))
    }
}

impl fmt::Debug for TexProjectBaselineView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("TexProjectBaselineView")
            .field(&self.0)
            .finish()
    }
}

impl PartialEq for TexProjectBaselineView {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for TexProjectBaselineView {}

/// Build the raw absolute target from the root's original bytes and the
/// validated relative path. Never round-trips raw bytes through lossy UTF-8.
pub(crate) fn project_relative_raw_path(
    root: &TexProjectRootPath,
    relative: &TexProjectRelativePath,
) -> std::ffi::OsString {
    let mut raw = root.as_os_str().as_bytes().to_vec();
    raw.push(b'/');
    raw.extend_from_slice(relative.as_str().as_bytes());
    std::ffi::OsString::from_vec(raw)
}

/// Display title for a member tab: the escaped leaf segment, matching the
/// project main tab title convention.
pub(crate) fn member_title(relative: &TexProjectRelativePath) -> String {
    let leaf = relative
        .segments()
        .last()
        .map(String::as_str)
        .unwrap_or(relative.as_str());
    escape_inventory_display(OsStr::new(leaf))
}

fn path_relative(path: &[Vec<u8>]) -> Option<TexProjectRelativePath> {
    let mut joined = Vec::new();
    for (index, segment) in path.iter().enumerate() {
        if index > 0 {
            joined.push(b'/');
        }
        joined.extend_from_slice(segment);
    }
    let text = String::from_utf8(joined).ok()?;
    TexProjectRelativePath::new_tex(&text).ok()
}

fn main_segments(relative: &TexProjectRelativePath) -> Vec<&[u8]> {
    relative.segments().iter().map(String::as_bytes).collect()
}

fn push_rows(
    nodes: &[nekooffice_platform::tex_project::TexProjectNode],
    depth: u8,
    main_segments: &[&[u8]],
    path: &mut Vec<Vec<u8>>,
    rows: &mut Vec<TexProjectRow>,
) {
    for node in nodes {
        let bytes = node.name().as_os_str().as_bytes().to_vec();
        path.push(bytes);
        let is_main = path.len() == main_segments.len()
            && path
                .iter()
                .zip(main_segments.iter())
                .all(|(left, right)| left.as_slice() == *right);
        let relative = (node.kind() == TexProjectEntryKind::RegularFile)
            .then(|| path_relative(path))
            .flatten();
        rows.push(TexProjectRow::new(
            depth,
            node.name().escaped_display(),
            node.kind(),
            is_main,
            relative,
        ));
        if !node.children().is_empty() {
            push_rows(node.children(), depth + 1, main_segments, path, rows);
        }
        path.pop();
    }
}

pub(crate) fn build_baseline(
    tree: &TexProjectTree,
    relative: &TexProjectRelativePath,
    root: TexProjectRootPath,
    root_identity: TexProjectRootIdentity,
) -> TexProjectBaseline {
    let main_segments = main_segments(relative);
    let mut rows = Vec::with_capacity(tree.entry_count());
    let mut path = Vec::new();
    push_rows(tree.entries(), 0, &main_segments, &mut path, &mut rows);
    let leaf = relative
        .segments()
        .last()
        .map(String::as_str)
        .unwrap_or(relative.as_str());
    let title = escape_inventory_display(OsStr::new(leaf));
    let main_display = escape_inventory_display(OsStr::new(relative.as_str()));
    TexProjectBaseline::new(
        rows,
        title,
        main_display,
        tree.truncated().is_some(),
        root,
        root_identity,
    )
}

#[cfg(test)]
#[path = "baseline_tests.rs"]
mod tests;
