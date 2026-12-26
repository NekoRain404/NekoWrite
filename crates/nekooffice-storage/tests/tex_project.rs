#[path = "tex_project/tree.rs"]
mod tree;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::selected_file::CreatedFileBaseline;
use nekooffice_storage::tex_project::{
    TEX_PROJECT_MAX_CONFIG_BYTES, TEX_PROJECT_MAX_MAIN_BYTES, TexProjectConfigBytes,
    TexProjectConfigRead, TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature,
    TexProjectMainBytes, TexProjectMainFile, TexProjectMainOutcome, TexProjectMainRefusal,
    TexProjectMainRequest, TexProjectNode, TexProjectPort, TexProjectRelativePath,
    TexProjectRelativePathError, TexProjectRequestError, TexProjectRootIdentity,
    TexProjectRootPath, TexProjectRootPathError, TexProjectSnapshot, TexProjectSnapshotOutcome,
    TexProjectSnapshotRefusal, TexProjectSnapshotRequest, TexProjectTree,
};
use nekooffice_storage::{Fingerprint, TargetIdentity};
use std::ffi::OsString;

#[test]
fn root_path_validation_is_raw_and_hides_bytes() {
    assert_eq!(
        TexProjectRootPath::new(""),
        Err(TexProjectRootPathError::Empty)
    );
    assert_eq!(
        TexProjectRootPath::new("rel"),
        Err(TexProjectRootPathError::Relative)
    );
    assert_eq!(
        TexProjectRootPath::new("/"),
        Err(TexProjectRootPathError::RootDirectory)
    );
    assert_eq!(
        TexProjectRootPath::new("/a/").unwrap_err(),
        TexProjectRootPathError::TrailingSeparator
    );
    for bad in ["/a//b", "/a/./b", "/a/../b"] {
        assert!(matches!(
            TexProjectRootPath::new(bad),
            Err(TexProjectRootPathError::EmptySegment)
                | Err(TexProjectRootPathError::CurrentDirectory)
                | Err(TexProjectRootPathError::ParentDirectory)
        ));
    }
    let path = TexProjectRootPath::new("/tmp/project space").unwrap();
    assert_eq!(
        path.as_os_str(),
        OsString::from("/tmp/project space").as_os_str()
    );
    let debug = format!("{path:?}");
    assert!(!debug.contains("project"));
    assert!(debug.contains("len="));
}

#[test]
fn relative_path_rules_and_tex_leaf() {
    assert!(TexProjectRelativePath::new("main.tex").is_ok());
    assert!(TexProjectRelativePath::new_tex("chapters/Main.TEX").is_ok());
    assert_eq!(
        TexProjectRelativePath::new_tex(".tex"),
        Err(TexProjectRelativePathError::NotTex)
    );
    assert_eq!(
        TexProjectRelativePath::new_tex("main.latex"),
        Err(TexProjectRelativePathError::NotTex)
    );
    for bad in ["/a", "a//b", "a/./b", "a/../b", ""] {
        assert!(TexProjectRelativePath::new(bad).is_err());
    }
    assert!(TexProjectRelativePath::new_tex(&format!("{}.tex", "a".repeat(256))).is_err());
    let path = TexProjectRelativePath::new_tex("a/b.tex").unwrap();
    assert_eq!(path.segments(), &["a".to_owned(), "b.tex".to_owned()]);
    assert!(path.is_tex());
    let debug = format!("{path:?}");
    assert!(!debug.contains("a/b"));
    assert!(debug.contains("len="));
}

#[test]
fn requests_errors_and_bytes_bounds() {
    let root = TexProjectRootPath::new("/tmp/p").unwrap();
    assert_eq!(
        TexProjectSnapshotRequest::new(root.clone(), 0).unwrap_err(),
        TexProjectRequestError::ZeroAttempt
    );
    let req = TexProjectSnapshotRequest::new(root.clone(), 7).unwrap();
    assert_eq!(req.attempt(), 7);
    assert!(format!("{req:?}").contains("attempt=7"));
    assert_eq!(
        TexProjectMainRequest::new(
            root,
            TexProjectRootIdentity::new(1, 2, 3, 4),
            TexProjectRelativePath::new("main.txt").unwrap(),
            1,
            TexProjectFileSignature::new("sig").unwrap(),
            1
        )
        .unwrap_err(),
        TexProjectRequestError::InvalidMainPath
    );
    assert_eq!(
        TexProjectConfigBytes::new(vec![0; TEX_PROJECT_MAX_CONFIG_BYTES])
            .unwrap()
            .bytes()
            .len(),
        TEX_PROJECT_MAX_CONFIG_BYTES
    );
    assert!(TexProjectConfigBytes::new(vec![0; TEX_PROJECT_MAX_CONFIG_BYTES + 1]).is_err());
    assert!(TexProjectMainBytes::new(vec![0; TEX_PROJECT_MAX_MAIN_BYTES]).is_ok());
    assert!(TexProjectMainBytes::new(vec![0; TEX_PROJECT_MAX_MAIN_BYTES + 1]).is_err());
    let main = TexProjectMainBytes::new(b"abc".to_vec()).unwrap();
    assert!(!format!("{main:?}").contains("abc"));
    let baseline = CreatedFileBaseline::new(
        TargetIdentity("secret-identity".to_owned()),
        Fingerprint("secret-content".to_owned()),
    )
    .unwrap();
    let file = TexProjectMainFile::new(main, baseline.clone());
    assert_eq!(file.bytes(), b"abc");
    assert_eq!(file.baseline(), &baseline);
    let debug = format!("{file:?}");
    assert!(!debug.contains("abc"));
    assert!(!debug.contains("secret"));
    assert!(debug.contains("bytes_len=3"));
    assert!(debug.contains("identity_len=15"));
    let _ = (
        TexProjectConfigRead::Absent,
        TexProjectSnapshotRefusal::RootMissing,
        TexProjectMainRefusal::MainMissing,
        TexProjectMainOutcome::Main(file),
    );
}

#[test]
fn signature_and_entry_debug_are_length_only() {
    assert!(TexProjectFileSignature::new("").is_err());
    assert!(TexProjectFileSignature::new("a".repeat(257)).is_err());
    let sig = TexProjectFileSignature::new("secret-signature").unwrap();
    assert_eq!(sig.as_str(), "secret-signature");
    assert!(!format!("{sig:?}").contains("secret"));
    let name = TexProjectEntryName::new("secret-name").unwrap();
    assert!(!format!("{name:?}").contains("secret"));
    let node = TexProjectNode::new(
        name,
        TexProjectEntryKind::RegularFile,
        Some(1),
        Some(sig),
        vec![],
    )
    .unwrap();
    let tree = TexProjectTree::new(vec![node], None).unwrap();
    let snapshot = TexProjectSnapshot::new(
        TexProjectRootIdentity::new(1, 2, 3, 4),
        tree,
        TexProjectConfigRead::Absent,
    );
    let debug = format!("{snapshot:?}");
    assert!(!debug.contains("secret"));
}

struct Unavailable;
impl TexProjectPort for Unavailable {
    fn read_snapshot(
        &self,
        _request: &TexProjectSnapshotRequest,
        _cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable)
    }
    fn read_main(
        &self,
        _request: &TexProjectMainRequest,
        _cancel: &CancelFlag,
    ) -> TexProjectMainOutcome {
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unavailable)
    }
}

#[test]
fn port_is_object_safe_and_fail_closed_default_shape() {
    let port: Box<dyn TexProjectPort> = Box::new(Unavailable);
    let root = TexProjectRootPath::new("/tmp/p").unwrap();
    let req = TexProjectSnapshotRequest::new(root, 1).unwrap();
    let outcome = port.read_snapshot(&req, &CancelFlag::new());
    assert_eq!(
        outcome,
        TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable)
    );
}

#[test]
fn root_identity_debug_hides_numeric_values() {
    let identity = TexProjectRootIdentity::new(91, 92, 93, 0o40700);
    let debug = format!("{identity:?}");
    assert_eq!(debug, "TexProjectRootIdentity(..)");
    for bad in ["91", "92", "93", "40700"] {
        assert!(!debug.contains(bad), "{debug}");
    }
}
