use nekooffice_storage::tex_project::{
    TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature, TexProjectLookup,
    TexProjectNode, TexProjectRelativePath, TexProjectTree, TexProjectTreeError,
    TexProjectTruncation,
};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

fn sig(s: &str) -> TexProjectFileSignature {
    TexProjectFileSignature::new(s).expect("sig")
}

fn file(name: &str, size: u64) -> TexProjectNode {
    TexProjectNode::new(
        TexProjectEntryName::new(name).unwrap(),
        TexProjectEntryKind::RegularFile,
        Some(size),
        Some(sig("s")),
        Vec::new(),
    )
    .unwrap()
}

fn dir(name: &str, children: Vec<TexProjectNode>) -> TexProjectNode {
    TexProjectNode::new(
        TexProjectEntryName::new(name).unwrap(),
        TexProjectEntryKind::Directory,
        None,
        None,
        children,
    )
    .unwrap()
}

#[test]
fn node_shape_errors_are_exact() {
    let name = || TexProjectEntryName::new("a").unwrap();
    assert_eq!(
        TexProjectNode::new(name(), TexProjectEntryKind::RegularFile, None, None, vec![]),
        Err(nekooffice_storage::tex_project::TexProjectNodeError::MissingSize)
    );
    assert_eq!(
        TexProjectNode::new(
            name(),
            TexProjectEntryKind::RegularFile,
            Some(1),
            None,
            vec![]
        ),
        Err(nekooffice_storage::tex_project::TexProjectNodeError::MissingSignature)
    );
    assert_eq!(
        TexProjectNode::new(
            name(),
            TexProjectEntryKind::Directory,
            Some(1),
            None,
            vec![]
        ),
        Err(nekooffice_storage::tex_project::TexProjectNodeError::UnexpectedSize)
    );
    assert_eq!(
        TexProjectNode::new(
            name(),
            TexProjectEntryKind::Directory,
            None,
            Some(sig("s")),
            vec![]
        ),
        Err(nekooffice_storage::tex_project::TexProjectNodeError::UnexpectedSignature)
    );
    assert_eq!(
        TexProjectNode::new(
            name(),
            TexProjectEntryKind::Symlink,
            None,
            None,
            vec![file("child", 1)]
        ),
        Err(nekooffice_storage::tex_project::TexProjectNodeError::ChildrenOnNonDirectory)
    );
}

#[test]
fn tree_validation_sorts_uniqueness_depth_and_entry_limit() {
    let unsorted = vec![file("b", 1), file("a", 2)];
    assert_eq!(
        TexProjectTree::new(unsorted, None).unwrap_err(),
        TexProjectTreeError::Unsorted
    );
    assert_eq!(
        TexProjectTree::new(vec![file("a", 1), file("a", 2)], None).unwrap_err(),
        TexProjectTreeError::DuplicateName
    );
    let mut deep = vec![file("x", 1)];
    for depth in 0..8 {
        deep = vec![dir(&format!("d{depth}"), deep)];
    }
    assert_eq!(
        TexProjectTree::new(deep, None).unwrap_err(),
        TexProjectTreeError::DepthExceeded
    );
    let entries: Vec<_> = (0..512).map(|i| file(&format!("f{i:04}"), 1)).collect();
    assert!(TexProjectTree::new(entries.clone(), None).is_ok());
    assert_eq!(
        TexProjectTree::new(entries.clone(), Some(TexProjectTruncation::EntryLimit))
            .unwrap()
            .entry_count(),
        512
    );
    assert_eq!(
        TexProjectTree::new(
            entries[..511].to_vec(),
            Some(TexProjectTruncation::EntryLimit)
        )
        .unwrap_err(),
        TexProjectTreeError::EntryLimitMismatch
    );
    let mut too_many = entries;
    too_many.push(file("f9999", 1));
    assert_eq!(
        TexProjectTree::new(too_many, None).unwrap_err(),
        TexProjectTreeError::TooManyEntries
    );
}

#[test]
fn lookup_distinguishes_missing_not_dir_unsafe_and_found() {
    let tree = TexProjectTree::new(
        vec![
            dir("chapters", vec![file("main.tex", 3)]),
            TexProjectNode::new(
                TexProjectEntryName::new("link").unwrap(),
                TexProjectEntryKind::Symlink,
                None,
                None,
                vec![],
            )
            .unwrap(),
            file("main.tex", 1),
        ],
        None,
    )
    .unwrap();
    let found = TexProjectRelativePath::new_tex("chapters/main.tex").unwrap();
    assert!(matches!(tree.lookup(&found), TexProjectLookup::Found(n) if n.size_bytes() == Some(3)));
    let missing = TexProjectRelativePath::new_tex("chapters/none.tex").unwrap();
    assert_eq!(tree.lookup(&missing), TexProjectLookup::Missing);
    let not_dir = TexProjectRelativePath::new_tex("main.tex/child.tex").unwrap();
    assert_eq!(tree.lookup(&not_dir), TexProjectLookup::NotDirectory);
    let unsafe_link = TexProjectRelativePath::new_tex("link/main.tex").unwrap();
    assert_eq!(
        tree.lookup(&unsafe_link),
        TexProjectLookup::UnsafeIntermediate
    );
}

#[test]
fn entry_names_reject_bad_shapes_and_debug_is_length_only() {
    for bad in [b"".as_slice(), b"a/b", b"a\0b", b".", b".."] {
        assert!(TexProjectEntryName::new(OsString::from_vec(bad.to_vec())).is_err());
    }
    let long = vec![b'a'; 256];
    assert!(TexProjectEntryName::new(OsString::from_vec(long)).is_err());
    let name = TexProjectEntryName::new("bad\nname").unwrap();
    let debug = format!("{name:?}");
    assert!(!debug.contains("bad"));
    assert!(debug.contains("len="));
}
