//! Slot path, special-file, size and base-class scenarios through the real port.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use nekooffice_migration::migration_intent::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES,
};
use nekooffice_migration::reconciliation::{MigrationReviewOutcome, inspect_pending_migration};
use nekooffice_platform::LinuxMarkerSlotPort;

use super::support::*;

#[test]
fn final_symlink_markers_are_rejected_without_following_or_writes() {
    for (label, target_name) in [
        ("dangling", "missing-target.bin"),
        ("to-file", "outside-target.bin"),
    ] {
        let fixture = Fixture::new(&format!("symlink-{label}"));
        let base = ascii_base(fixture.root());
        let binding = legacy_only_binding(&base);
        let outside = fixture.path(target_name);
        let marker = marker_path(&base);
        if label == "to-file" {
            fs::write(&outside, b"outside sentinel\0\xFA").expect("write symlink target file");
        }
        // Relative target keeps the symlink dangling for the dangling case and
        // resolves to a real sibling regular file for the to-file case.
        let link_target = PathBuf::from("..").join(target_name);
        symlink(&link_target, &marker).expect("create marker symlink");
        let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
        assert!(
            matches!(outcome, MigrationReviewOutcome::SlotUnsafePath),
            "{label} symlink must map to SlotUnsafePath, got {outcome:?}"
        );
        assert_eq!(
            fs::read_link(&marker).expect("symlink unchanged"),
            link_target
        );
        if label == "to-file" {
            assert_eq!(
                fs::read(&outside).expect("outside file unchanged"),
                b"outside sentinel\0\xFA"
            );
        }
    }
}

#[test]
fn ancestor_symlink_in_slot_base_is_rejected_without_following_or_writes() {
    let fixture = Fixture::new("ancestor-symlink");
    // The slot base sits under a symlinked parent component, so openat2 must
    // reject an ancestor symlink rather than only a final-component link.
    let real_parent = fixture.path("real-parent");
    fs::create_dir(&real_parent).expect("create real parent");
    let slot_leaf = OsStr::new("slot-base");
    let real_base = populate_base(&real_parent, slot_leaf, true, false);
    let binding_marker = marker_path(&real_base);
    let protocol = legacy_only_binding(&real_base);
    let bytes = matching_record_bytes(&protocol);
    fs::write(&binding_marker, bytes.as_slice()).expect("write real base marker");
    let link_parent = fixture.path("link-parent");
    symlink("real-parent", &link_parent).expect("create ancestor symlink");
    let link_base = link_parent.join(slot_leaf);
    let binding = legacy_only_binding(&link_base);
    let marker = marker_path(&real_base);
    let tree_before = snapshot_tree(fixture.root());
    let marker_before = marker_fingerprint(&marker, true);
    let outcome = review(&binding);
    let marker_after = marker_fingerprint(&marker, true);
    let tree_after = snapshot_tree(fixture.root());
    assert_eq!(
        outcome_variant(&outcome),
        "SlotUnsafePath",
        "ancestor symlink must map to SlotUnsafePath, got {outcome:?}"
    );
    assert_eq!(marker_after, marker_before);
    assert_eq!(tree_after, tree_before);
    assert_eq!(
        fs::read_link(&link_parent).expect("ancestor symlink unchanged"),
        Path::new("real-parent")
    );
    assert_entry_absent(&real_base.join("nekooffice"));
}

#[test]
fn non_regular_marker_targets_report_slot_not_regular_without_writes() {
    let fixture = Fixture::new("non-regular");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);

    fs::create_dir(&marker).expect("create directory marker");
    let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
    assert!(
        matches!(outcome, MigrationReviewOutcome::SlotNotRegular),
        "directory marker must map to SlotNotRegular, got {outcome:?}"
    );
    fs::remove_dir(&marker).expect("remove directory marker");

    if try_mkfifo(&marker) {
        let tree_before = snapshot_tree(fixture.root());
        let marker_before = marker_fingerprint(&marker, true);
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let port = LinuxMarkerSlotPort::new();
            let outcome = inspect_pending_migration(&binding, &port);
            let _ = sender.send(outcome);
        });
        let outcome = receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("FIFO inspection must not block"));
        worker.join().expect("FIFO inspection worker");
        let marker_after = marker_fingerprint(&marker, true);
        let tree_after = snapshot_tree(fixture.root());
        assert_eq!(marker_after, marker_before);
        assert_eq!(tree_after, tree_before);
        assert_new_root_absent(&base);
        assert!(
            matches!(outcome, MigrationReviewOutcome::SlotNotRegular),
            "FIFO marker must map to SlotNotRegular, got {outcome:?}"
        );
        fs::remove_file(&marker).expect("remove FIFO marker");
    }

    let fresh_binding = legacy_only_binding(&base);
    if let Some(listener) = bind_unix_socket(&base, MIGRATION_MARKER_LEAF) {
        let outcome = review_read_only(&fixture, &base, &marker, false, || review(&fresh_binding));
        assert!(
            matches!(outcome, MigrationReviewOutcome::SlotNotRegular),
            "socket marker must map to SlotNotRegular, got {outcome:?}"
        );
        drop(listener);
        fs::remove_file(&marker).expect("remove socket marker");
    }
}

#[test]
fn oversized_marker_reports_slot_oversized_read_only() {
    let fixture = Fixture::new("oversized");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    let oversized = vec![0xA5u8; MIGRATION_MARKER_MAX_FILE_BYTES + 1];
    assert_eq!(oversized.len(), 8345);
    fs::write(&marker, oversized.as_slice()).expect("write oversized marker");
    let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
    assert!(
        matches!(outcome, MigrationReviewOutcome::SlotOversized),
        "marker over 8344 bytes must map to SlotOversized, got {outcome:?}"
    );
    assert_eq!(fs::read(&marker).expect("marker unchanged"), oversized);
}

#[test]
fn missing_or_non_directory_slot_base_reports_finite_slot_outcomes() {
    let missing_fixture = Fixture::new("base-missing");
    let missing_base = missing_fixture.path("missing-base");
    let missing_binding = legacy_only_binding(&missing_base);
    let missing_marker = marker_path(&missing_base);
    let outcome = review_read_only(
        &missing_fixture,
        &missing_base,
        &missing_marker,
        false,
        || review(&missing_binding),
    );
    assert!(
        matches!(outcome, MigrationReviewOutcome::SlotBaseMissing),
        "missing slot base must map to SlotBaseMissing, got {outcome:?}"
    );
    assert_entry_absent(&missing_base);

    let file_fixture = Fixture::new("base-not-directory");
    let file_base = file_fixture.path("file-base");
    fs::write(&file_base, b"base is a file\0\xF9").expect("write file base");
    let file_binding = legacy_only_binding(&file_base);
    let file_marker = marker_path(&file_base);
    let outcome = review_read_only(&file_fixture, &file_base, &file_marker, false, || {
        review(&file_binding)
    });
    assert!(
        matches!(outcome, MigrationReviewOutcome::SlotBaseNotDirectory),
        "non-directory slot base must map to SlotBaseNotDirectory, got {outcome:?}"
    );
    assert_eq!(
        fs::read(&file_base).expect("file base unchanged"),
        b"base is a file\0\xF9"
    );
}
