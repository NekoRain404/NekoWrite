//! Permission-denied scenarios with metadata-only snapshots.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use nekooffice_migration::reconciliation::MigrationReviewOutcome;

use super::support::*;

fn assert_permission_outcome(outcome: MigrationReviewOutcome, label: &str) {
    match outcome {
        MigrationReviewOutcome::SlotPermissionDenied => {}
        other => {
            let uid = effective_uid();
            if uid == Some(0) {
                eprintln!("blocked: euid 0 bypasses permission checks for {label}; got {other:?}");
            } else {
                panic!("{label} expected SlotPermissionDenied, got {other:?} (euid={uid:?})");
            }
        }
    }
}

#[test]
fn unreadable_marker_reports_permission_denied_without_writes() {
    let fixture = Fixture::new("marker-permission");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    let bytes = matching_record_bytes(&binding);
    fs::write(&marker, bytes.as_slice()).expect("write valid marker");
    let contents_before = file_contents(fixture.root());
    let base_names_before = sorted_names(&base);
    let marker_mode = fs::metadata(&marker)
        .expect("marker metadata")
        .permissions()
        .mode();

    fs::set_permissions(&marker, fs::Permissions::from_mode(0o000)).expect("chmod marker 000");
    let tree_before = snapshot_tree_metadata(fixture.root());
    let marker_before = marker_fingerprint(&marker, false);
    let outcome = review(&binding);
    let marker_after = marker_fingerprint(&marker, false);
    let tree_after = snapshot_tree_metadata(fixture.root());
    fs::set_permissions(&marker, fs::Permissions::from_mode(marker_mode))
        .expect("restore marker mode");

    assert_permission_outcome(outcome, "unreadable marker");
    assert_eq!(marker_after, marker_before);
    assert_eq!(tree_after, tree_before);
    assert_eq!(fs::read(&marker).expect("marker bytes intact"), bytes);
    assert_eq!(file_contents(fixture.root()), contents_before);
    assert_eq!(sorted_names(&base), base_names_before);
    assert_new_root_absent(&base);
}

#[test]
fn unreadable_slot_base_reports_permission_denied_without_writes() {
    let fixture = Fixture::new("base-permission");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    let bytes = matching_record_bytes(&binding);
    fs::write(&marker, bytes.as_slice()).expect("write valid marker");
    let contents_before = file_contents(fixture.root());
    let base_names_before = sorted_names(&base);
    let base_mode = fs::metadata(&base)
        .expect("base metadata")
        .permissions()
        .mode();

    fs::set_permissions(&base, fs::Permissions::from_mode(0o000)).expect("chmod base 000");
    let tree_before = snapshot_without_descending(fixture.root(), &base);
    let base_meta_before = fs::symlink_metadata(&base).expect("base metadata");
    let outcome = review(&binding);
    let base_meta_after = fs::symlink_metadata(&base).expect("base metadata");
    let tree_after = snapshot_without_descending(fixture.root(), &base);
    fs::set_permissions(&base, fs::Permissions::from_mode(base_mode)).expect("restore base mode");

    assert_permission_outcome(outcome, "unreadable slot base");
    assert_eq!(entry_meta(&base_meta_after), entry_meta(&base_meta_before));
    assert_eq!(tree_after, tree_before);
    assert_eq!(fs::read(&marker).expect("marker bytes intact"), bytes);
    assert_eq!(file_contents(fixture.root()), contents_before);
    assert_eq!(sorted_names(&base), base_names_before);
    assert_new_root_absent(&base);
}
