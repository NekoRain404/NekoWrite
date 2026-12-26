//! Tests split from baseline.rs to keep the module under its line budget.
use super::*;
use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature, TexProjectNode,
};
use std::os::unix::ffi::OsStringExt;

fn file(n: &str) -> TexProjectNode {
    TexProjectNode::new(
        TexProjectEntryName::new(n).unwrap(),
        TexProjectEntryKind::RegularFile,
        Some(1),
        Some(TexProjectFileSignature::new("sig").unwrap()),
        vec![],
    )
    .unwrap()
}

fn root() -> TexProjectRootPath {
    TexProjectRootPath::new("/tmp/nko-baseline-root").unwrap()
}

fn identity() -> TexProjectRootIdentity {
    TexProjectRootIdentity::new(1111, 2222, 3333, 0o40700)
}

fn baseline_tree() -> TexProjectTree {
    TexProjectTree::new(
        vec![
            TexProjectNode::new(
                TexProjectEntryName::new("chapters").unwrap(),
                TexProjectEntryKind::Directory,
                None,
                None,
                vec![file("a.tex"), file("notes.txt")],
            )
            .unwrap(),
            file("main.tex"),
            TexProjectNode::new(
                TexProjectEntryName::new("raw").unwrap(),
                TexProjectEntryKind::Symlink,
                None,
                None,
                vec![],
            )
            .unwrap(),
        ],
        None,
    )
    .unwrap()
}

#[test]
fn rows_carry_depth_main_marker_and_activatable_relative() {
    let tree = baseline_tree();
    let main = TexProjectRelativePath::new_tex("chapters/a.tex").unwrap();
    let baseline = build_baseline(&tree, &main, root(), identity());
    let rows = baseline.rows();
    assert_eq!(rows.len(), 5);
    assert_eq!(
        (rows[0].name(), rows[0].depth(), rows[0].is_main()),
        ("chapters", 0, false)
    );
    assert_eq!(rows[0].relative(), None);
    assert_eq!(
        (rows[1].name(), rows[1].depth(), rows[1].is_main()),
        ("a.tex", 1, true)
    );
    assert_eq!(
        rows[1].relative().map(TexProjectRelativePath::as_str),
        Some("chapters/a.tex")
    );
    assert_eq!(rows[2].name(), "notes.txt");
    assert_eq!(rows[2].relative(), None);
    assert_eq!(rows[3].name(), "main.tex");
    assert_eq!(
        rows[3].relative().map(TexProjectRelativePath::as_str),
        Some("main.tex")
    );
    assert_eq!(rows[4].name(), "raw");
    assert_eq!(rows[4].relative(), None);
    assert_eq!(baseline.title(), "a.tex");
    assert_eq!(baseline.main_display(), "chapters/a.tex");
    assert_eq!(baseline.root().as_os_str(), root().as_os_str());
    assert_eq!(baseline.root_identity(), identity());
}

#[test]
fn non_utf8_and_uppercase_tex_rows_follow_the_frozen_rule() {
    let invalid =
        std::ffi::OsString::from_vec(vec![b'b', b'a', b'd', 0xff, b'.', b't', b'e', b'x']);
    let tree = TexProjectTree::new(
        vec![
            file("Chapter.TEX"),
            TexProjectNode::new(
                TexProjectEntryName::new(invalid).unwrap(),
                TexProjectEntryKind::RegularFile,
                Some(1),
                Some(TexProjectFileSignature::new("sig").unwrap()),
                vec![],
            )
            .unwrap(),
        ],
        None,
    )
    .unwrap();
    let main = TexProjectRelativePath::new_tex("Chapter.TEX").unwrap();
    let baseline = build_baseline(&tree, &main, root(), identity());
    assert_eq!(
        baseline.rows()[0]
            .relative()
            .map(TexProjectRelativePath::as_str),
        Some("Chapter.TEX")
    );
    assert_eq!(baseline.rows()[1].relative(), None);
}

#[test]
fn raw_path_uses_original_root_bytes_and_member_title_escapes_leaf() {
    let raw_root =
        TexProjectRootPath::new(std::ffi::OsString::from_vec(b"/tmp/proj-\xff".to_vec())).unwrap();
    let relative = TexProjectRelativePath::new_tex("chapters/ch1.tex").unwrap();
    let raw = project_relative_raw_path(&raw_root, &relative);
    assert_eq!(
        raw.as_bytes(),
        b"/tmp/proj-\xff/chapters/ch1.tex".as_slice()
    );
    assert_eq!(member_title(&relative), "ch1.tex");
}

#[test]
fn baseline_and_view_debug_hide_root_bytes_names_and_identity_values() {
    let baseline = build_baseline(
        &baseline_tree(),
        &TexProjectRelativePath::new_tex("main.tex").unwrap(),
        root(),
        identity(),
    );
    let debug = format!("{baseline:?}");
    for bad in [
        "nko-baseline-root",
        "chapters",
        "main.tex",
        "1111",
        "2222",
        "3333",
        "40700",
    ] {
        assert!(!debug.contains(bad), "{debug}");
    }
    let view = TexProjectBaselineView::new(baseline.clone());
    let view_debug = format!("{view:?}");
    assert!(!view_debug.contains("nko-baseline-root"));
    assert!(!view_debug.contains("1111"));
    assert!(view.ptr_eq(&view.clone()));
    assert!(!view.ptr_eq(&TexProjectBaselineView::new(baseline)));
    assert!(view.relative_activatable(&TexProjectRelativePath::new_tex("chapters/a.tex").unwrap()));
    assert!(
        !view.relative_activatable(&TexProjectRelativePath::new("chapters/notes.txt").unwrap())
    );
}
