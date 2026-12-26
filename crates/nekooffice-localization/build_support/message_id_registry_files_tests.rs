use super::*;

// Unix-only: non-Unix metadata_identity is None, so open_checked only rechecks
// symlink/file type and cannot detect a same-type replacement window.
#[test]
fn open_checked_rejects_symlink_swap_and_inode_change() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("nko-loc-open-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("root");
    let path = root.join("20_swap.ids");
    fs::write(&path, "One\n").expect("write");
    let metadata = fs::symlink_metadata(&path).expect("metadata");
    let scanned = ScannedFile {
        name: "20_swap.ids".to_owned(),
        path: path.clone(),
        identity: metadata_identity(&metadata),
    };
    let other = root.join("other.ids");
    fs::write(&other, "Two\n").expect("other");
    fs::remove_file(&path).expect("remove");
    std::os::unix::fs::symlink(&other, &path).expect("symlink");
    assert!(matches!(
        open_checked(&scanned),
        Err(InvalidFileType { .. })
    ));

    fs::remove_file(&path).expect("remove symlink");
    fs::write(&path, "Two\n").expect("replacement");
    assert!(matches!(open_checked(&scanned), Err(Io { .. })));
    let _ = fs::remove_dir_all(&root);
}
