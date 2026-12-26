//! Pure TeX project baseline UI model: rows, baseline, prepared snapshot and
//! main-file resolution aligned with the Linux snapshot adapter.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::sync::Arc;

use nekooffice_migration::escape_inventory_display;
use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectFileSignature, TexProjectLookup, TexProjectRelativePath,
    TexProjectTree,
};
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};
use nekooffice_tex::TexSource;
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexProjectRow {
    depth: u8,
    name: String,
    kind: TexProjectEntryKind,
    is_main: bool,
}

impl TexProjectRow {
    pub(crate) fn new(depth: u8, name: String, kind: TexProjectEntryKind, is_main: bool) -> Self {
        Self {
            depth,
            name,
            kind,
            is_main,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexProjectBaseline {
    rows: Arc<[TexProjectRow]>,
    title: String,
    main_display: String,
    truncated: bool,
}

impl TexProjectBaseline {
    pub(crate) fn new(
        rows: Vec<TexProjectRow>,
        title: String,
        main_display: String,
        truncated: bool,
    ) -> Self {
        Self {
            rows: Arc::from(rows),
            title,
            main_display,
            truncated,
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
}

impl core::fmt::Debug for TexProjectBaselineView {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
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

/// Bound save target and verified creation baseline for the project main file.
/// Fields stay opaque: Debug reports lengths only.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct TexProjectMainBinding {
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
}

impl TexProjectMainBinding {
    pub(crate) fn new(target: SelectedFileTarget, baseline: CreatedFileBaseline) -> Self {
        Self { target, baseline }
    }

    #[allow(dead_code)]
    pub(crate) fn target(&self) -> &SelectedFileTarget {
        &self.target
    }

    #[allow(dead_code)]
    pub(crate) fn baseline(&self) -> &CreatedFileBaseline {
        &self.baseline
    }

    pub(crate) fn into_parts(self) -> (SelectedFileTarget, CreatedFileBaseline) {
        (self.target, self.baseline)
    }
}

impl core::fmt::Debug for TexProjectMainBinding {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("TexProjectMainBinding")
            .field("target_len", &self.target.as_os_str().len())
            .field("baseline", &self.baseline)
            .finish()
    }
}

pub(crate) struct PreparedTexProject {
    baseline: TexProjectBaselineView,
    source: TexSource,
    binding: TexProjectMainBinding,
}

impl PreparedTexProject {
    pub(crate) fn new(
        baseline: TexProjectBaselineView,
        source: TexSource,
        binding: TexProjectMainBinding,
    ) -> Self {
        Self {
            baseline,
            source,
            binding,
        }
    }

    pub(crate) fn baseline(&self) -> &TexProjectBaselineView {
        &self.baseline
    }

    #[allow(dead_code)]
    pub(crate) fn title(&self) -> &str {
        self.baseline.title()
    }

    #[allow(dead_code)]
    pub(crate) fn source(&self) -> &TexSource {
        &self.source
    }

    pub(crate) fn into_parts(self) -> (TexProjectBaselineView, TexSource, TexProjectMainBinding) {
        (self.baseline, self.source, self.binding)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TexProjectUi {
    prepared: Stored<Option<PreparedTexProject>>,
}

impl TexProjectUi {
    pub(crate) fn new() -> Self {
        Self {
            prepared: stored(None),
        }
    }

    pub(crate) fn has_prepared(&self) -> bool {
        self.prepared.with(|slot| slot.is_some())
    }

    pub(crate) fn set_prepared(&self, prepared: PreparedTexProject) {
        self.prepared.with(|slot| *slot = Some(prepared));
    }

    pub(crate) fn take_prepared(&self) -> Option<PreparedTexProject> {
        self.prepared.with(|slot| slot.take())
    }

    pub(crate) fn clear_prepared(&self) -> Option<PreparedTexProject> {
        self.take_prepared()
    }

    pub(crate) fn baseline(&self) -> Option<TexProjectBaselineView> {
        self.prepared
            .with(|slot| slot.as_ref().map(|prepared| prepared.baseline().clone()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProjectMainError {
    Missing,
    NotRegular,
    Unsafe,
}

pub(crate) struct ResolvedMain {
    pub(crate) size_bytes: u64,
    pub(crate) signature: TexProjectFileSignature,
}

pub(crate) fn resolve_project_main(
    tree: &TexProjectTree,
    relative: &TexProjectRelativePath,
) -> Result<ResolvedMain, ProjectMainError> {
    match tree.lookup(relative) {
        TexProjectLookup::Found(node) => match node.kind() {
            TexProjectEntryKind::RegularFile => match (node.size_bytes(), node.signature()) {
                (Some(size_bytes), Some(signature)) => Ok(ResolvedMain {
                    size_bytes,
                    signature: signature.clone(),
                }),
                _ => Err(ProjectMainError::Unsafe),
            },
            TexProjectEntryKind::Symlink => Err(ProjectMainError::Unsafe),
            _ => Err(ProjectMainError::NotRegular),
        },
        TexProjectLookup::Missing | TexProjectLookup::NotDirectory => {
            Err(ProjectMainError::Missing)
        }
        TexProjectLookup::UnsafeIntermediate => Err(ProjectMainError::Unsafe),
    }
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
        rows.push(TexProjectRow::new(
            depth,
            node.name().escaped_display(),
            node.kind(),
            is_main,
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
    TexProjectBaseline::new(rows, title, main_display, tree.truncated().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_platform::tex_project::{
        TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature, TexProjectNode,
    };

    fn file(n: &str, m: bool) -> TexProjectNode {
        let _ = m;
        TexProjectNode::new(
            TexProjectEntryName::new(n).unwrap(),
            TexProjectEntryKind::RegularFile,
            Some(1),
            Some(TexProjectFileSignature::new("sig").unwrap()),
            vec![],
        )
        .unwrap()
    }

    #[test]
    fn rows_carry_depth_main_marker_and_escaped_names() {
        let tree = TexProjectTree::new(
            vec![
                TexProjectNode::new(
                    TexProjectEntryName::new("chapters").unwrap(),
                    TexProjectEntryKind::Directory,
                    None,
                    None,
                    vec![file("a.tex", true)],
                )
                .unwrap(),
                file("main.tex", true),
            ],
            None,
        )
        .unwrap();
        let main = TexProjectRelativePath::new_tex("chapters/a.tex").unwrap();
        let baseline = build_baseline(&tree, &main);
        let rows = baseline.rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (rows[0].name(), rows[0].depth(), rows[0].is_main()),
            ("chapters", 0, false)
        );
        assert_eq!(
            (rows[1].name(), rows[1].depth(), rows[1].is_main()),
            ("a.tex", 1, true)
        );
        assert_eq!(
            (rows[2].name(), rows[2].depth(), rows[2].is_main()),
            ("main.tex", 0, false)
        );
        assert_eq!(baseline.title(), "a.tex");
        assert_eq!(baseline.main_display(), "chapters/a.tex");
    }
}
