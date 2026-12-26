//! Pure TeX project binding, prepared snapshot and main-file resolution.
//! Row/baseline types live in `baseline.rs`.

use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectFileSignature, TexProjectLookup, TexProjectRelativePath,
    TexProjectTree,
};
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};
use nekooffice_tex::TexSource;
use nsh_core::prelude::*;

use super::baseline::TexProjectBaselineView;

/// Bound save target and verified creation baseline for a project file.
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

    #[allow(dead_code)]
    pub(crate) fn binding(&self) -> &TexProjectMainBinding {
        &self.binding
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

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_platform::tex_project::{
        TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature, TexProjectNode,
    };

    fn file_node(n: &str) -> TexProjectNode {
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
    fn resolve_main_accepts_regular_tex_and_refuses_unsafe_nodes() {
        let tree = TexProjectTree::new(
            vec![
                TexProjectNode::new(
                    TexProjectEntryName::new("dir.tex").unwrap(),
                    TexProjectEntryKind::Directory,
                    None,
                    None,
                    vec![],
                )
                .unwrap(),
                TexProjectNode::new(
                    TexProjectEntryName::new("link.tex").unwrap(),
                    TexProjectEntryKind::Symlink,
                    None,
                    None,
                    vec![],
                )
                .unwrap(),
                file_node("main.tex"),
            ],
            None,
        )
        .unwrap();
        let resolved =
            resolve_project_main(&tree, &TexProjectRelativePath::new_tex("main.tex").unwrap())
                .expect("main");
        assert_eq!(resolved.size_bytes, 1);
        assert_eq!(resolved.signature.as_str(), "sig");
        assert_eq!(
            resolve_project_main(&tree, &TexProjectRelativePath::new_tex("link.tex").unwrap())
                .err(),
            Some(ProjectMainError::Unsafe)
        );
        assert_eq!(
            resolve_project_main(&tree, &TexProjectRelativePath::new_tex("dir.tex").unwrap()).err(),
            Some(ProjectMainError::NotRegular)
        );
        assert_eq!(
            resolve_project_main(
                &tree,
                &TexProjectRelativePath::new_tex("missing.tex").unwrap()
            )
            .err(),
            Some(ProjectMainError::Missing)
        );
    }
}
