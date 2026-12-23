use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::thread;

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootEntries, FreshRootEntry, FreshRootGuardState,
    FreshRootPort, FreshRootRecordFile, FreshRootRecordObservation,
};
use rustix::process::geteuid;

use crate::linux_fresh_root::create::{CreatePoint, create_with_hook};

use super::*;

#[test]
fn create_confirms_limited_structure_and_reads_back_exact_bytes() {
    let fixture = Fixture::new("confirm");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let observation = created_observation(port().create(&request, &CancelFlag::new()));

    let expected_entry = FreshRootEntry::new(ROOT_RECORD_LEAF).expect("record leaf");
    assert_eq!(
        observation.entries(),
        &FreshRootEntries::One(expected_entry)
    );
    let expected_record =
        FreshRootRecordFile::new(true, FIXED_RECORD.to_vec()).expect("bounded record");
    assert_eq!(
        observation.record(),
        &FreshRootRecordObservation::Present(expected_record)
    );
    assert_eq!(observation.guards(), [FreshRootGuardState::Absent; 2]);
    let metadata = fs::symlink_metadata(target_path(&base)).expect("target metadata");
    let directory = observation.directory();
    assert_eq!(directory.dev(), metadata.dev());
    assert_eq!(directory.ino(), metadata.ino());
    assert_eq!(directory.uid(), metadata.uid());
    assert_eq!(directory.mode(), metadata.mode());
    assert!(directory.is_directory());
    assert_eq!(
        directory.owner_matches_euid(),
        metadata.uid() == geteuid().as_raw()
    );
    assert!(directory.path_matches_fd());
    assert!(directory.mode() & 0o077 == 0);
    assert!(observation.base_sync_confirmed());
    assert!(observation.commit_confirmed());

    assert_eq!(
        fs::read(record_path(&base)).expect("read record"),
        FIXED_RECORD
    );
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);
}

#[test]
fn base_missing_is_refused_without_creating_ancestors() {
    let fixture = Fixture::new("missing-base");
    let base = fixture.path("absent").join("nested");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::BaseMissing),
        "{outcome:?}"
    );
    assert!(!fixture.path("absent").exists());
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn base_regular_file_is_base_not_directory() {
    let fixture = Fixture::new("base-file");
    let base = fixture.path("base-file");
    fs::write(&base, b"not a directory").expect("write base file");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::BaseNotDirectory),
        "{outcome:?}"
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn base_permission_denied_is_classified_unless_root() {
    let fixture = Fixture::new("base-denied");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    fs::set_permissions(&base, fs::Permissions::from_mode(0o000)).expect("lock base");
    if geteuid().is_root() {
        // Root bypasses directory permissions; document rather than fake.
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore base");
        return;
    }
    let outcome = port().create(&request, &CancelFlag::new());
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("restore base");
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::BasePermissionDenied),
        "{outcome:?}"
    );
    assert!(!target_path(&base).exists());
}

#[test]
fn base_and_ancestor_symlinks_are_unsafe_base() {
    let fixture = Fixture::new("base-link");
    let real = fixture.path("real");
    fs::create_dir(&real).expect("create real dir");
    fs::create_dir(real.join("sub")).expect("create real sub");

    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("create final symlink");
    let request = request_for(&final_link, FIXED_RECORD);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::UnsafeBase),
        "{outcome:?}"
    );
    assert!(!real.join(TARGET).exists());

    let dir_link = fixture.path("dir-link");
    symlink(&real, &dir_link).expect("create ancestor symlink");
    let ancestor_base = dir_link.join("sub");
    let request = request_for(&ancestor_base, FIXED_RECORD);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::UnsafeBase),
        "{outcome:?}"
    );
    assert!(!real.join("sub").join(TARGET).exists());

    let dangling = fixture.path("dangling-link");
    symlink(fixture.path("missing"), &dangling).expect("create dangling symlink");
    let request = request_for(&dangling, FIXED_RECORD);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::UnsafeBase),
        "{outcome:?}"
    );
}

#[test]
fn existing_target_file_or_directory_is_already_present_and_untouched() {
    let fixture = Fixture::new("existing-target");
    let base = fixture.path("base-file-target");
    fs::create_dir(&base).expect("base");
    fs::write(base.join(TARGET), b"existing file bytes").expect("target file");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(outcome, FreshRootCreateOutcome::AlreadyPresent);
    assert_eq!(snapshot_tree(&fixture.root), before);

    let base = fixture.path("base-dir-target");
    fs::create_dir(&base).expect("base");
    let existing = base.join(TARGET);
    fs::create_dir(&existing).expect("existing target dir");
    fs::write(existing.join("sentinel.bin"), b"keep me").expect("sentinel");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(outcome, FreshRootCreateOutcome::AlreadyPresent);
    assert_eq!(snapshot_tree(&fixture.root), before);
    assert!(!existing.join(ROOT_RECORD_LEAF).exists());
}

#[test]
fn mkdir_eexist_race_does_not_adopt_existing_directory() {
    let fixture = Fixture::new("eexist");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let existing = target_path(&base);
    let outcome = create_with_hook(&request, &CancelFlag::new(), |point| {
        if point == CreatePoint::BeforeMkdir {
            fs::create_dir(&existing).expect("concurrent target dir");
            fs::write(existing.join("sentinel.bin"), b"other owner").expect("sentinel");
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::AlreadyPresent);
    assert_eq!(
        fs::read(existing.join("sentinel.bin")).expect("sentinel"),
        b"other owner"
    );
    assert!(!existing.join(ROOT_RECORD_LEAF).exists());
    assert_eq!(entry_names(&existing), vec!["sentinel.bin"]);
}

#[test]
fn present_guard_reports_guard_present_without_creating_target() {
    let fixture = Fixture::new("guard");
    let base = fixture.path("legacy");
    fs::create_dir(&base).expect("base");
    fs::write(base.join(GUARD_LEGACY), b"legacy marker").expect("legacy guard");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::GuardPresent),
        "{outcome:?}"
    );
    assert_eq!(snapshot_tree(&fixture.root), before);

    let base = fixture.path("marker");
    fs::create_dir(&base).expect("base");
    symlink("missing-marker", base.join(GUARD_MARKER)).expect("dangling marker");
    let request = request_for(&base, FIXED_RECORD);
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &CancelFlag::new());
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::GuardPresent),
        "{outcome:?}"
    );
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn concurrent_creates_confirm_once_and_never_overwrite() {
    let fixture = Fixture::new("concurrent");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let outcomes = thread::scope(|scope| {
        let first = scope.spawn(|| port().create(&request, &CancelFlag::new()));
        let second = scope.spawn(|| port().create(&request, &CancelFlag::new()));
        vec![
            first.join().expect("first join"),
            second.join().expect("second join"),
        ]
    });
    let created = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, FreshRootCreateOutcome::CreatedConfirmed(_)))
        .count();
    let already = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, FreshRootCreateOutcome::AlreadyPresent))
        .count();
    assert_eq!(created, 1, "{outcomes:?}");
    assert_eq!(already, 1, "{outcomes:?}");
    assert_eq!(fs::read(record_path(&base)).expect("record"), FIXED_RECORD);
    assert_eq!(entry_names(&target_path(&base)), vec![ROOT_RECORD_LEAF]);
}

#[test]
fn pre_mkdir_cancellation_refuses_without_side_effects() {
    let fixture = Fixture::new("cancel-before");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let cancel = CancelFlag::new();
    cancel.cancel();
    let before = snapshot_tree(&fixture.root);
    let outcome = port().create(&request, &cancel);
    assert_eq!(
        refusal(&outcome),
        Some(FreshRootRefusal::Cancelled),
        "{outcome:?}"
    );
    assert!(!target_path(&base).exists());
    assert_eq!(snapshot_tree(&fixture.root), before);
}

#[test]
fn cancel_after_mkdir_reports_may_have_changed_and_keeps_residue() {
    let fixture = Fixture::new("cancel-after-mkdir");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let cancel = CancelFlag::new();
    let outcome = create_with_hook(&request, &cancel, |point| {
        if point == CreatePoint::AfterMkdir {
            cancel.cancel();
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::MayHaveChanged);
    assert!(target_path(&base).is_dir());
    assert_eq!(entry_names(&target_path(&base)), Vec::<String>::new());
}

#[test]
fn cancel_after_commit_still_reports_may_have_changed() {
    let fixture = Fixture::new("cancel-after-commit");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let cancel = CancelFlag::new();
    let outcome = create_with_hook(&request, &cancel, |point| {
        if point == CreatePoint::AfterCommit {
            cancel.cancel();
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::MayHaveChanged);
    assert_eq!(fs::read(record_path(&base)).expect("record"), FIXED_RECORD);
}

#[test]
fn permission_change_after_mkdir_is_indeterminate() {
    let fixture = Fixture::new("perm-change");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let target = target_path(&base);
    let outcome = create_with_hook(&request, &CancelFlag::new(), |point| {
        if point == CreatePoint::AfterOpenTarget {
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755))
                .expect("change target permissions");
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::Indeterminate);
    let mode = fs::symlink_metadata(&target).expect("metadata").mode();
    assert_eq!(mode & 0o077, 0o055);
}

#[test]
fn replaced_directory_before_final_verify_is_indeterminate() {
    let fixture = Fixture::new("replace");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let target = target_path(&base);
    let moved = base.join("moved-away");
    let moved_hook = moved.clone();
    let target_hook = target.clone();
    let outcome = create_with_hook(&request, &CancelFlag::new(), move |point| {
        if point == CreatePoint::BeforeFinalVerify {
            fs::rename(&target_hook, &moved_hook).expect("move created dir");
            fs::create_dir(&target_hook).expect("replace target path");
            fs::set_permissions(&target_hook, fs::Permissions::from_mode(0o700))
                .expect("replacement mode");
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::Indeterminate);
    assert!(moved.join(ROOT_RECORD_LEAF).is_file());
    assert_eq!(entry_names(&target), Vec::<String>::new());
}

#[test]
fn tampered_record_after_commit_is_indeterminate() {
    let fixture = Fixture::new("tamper");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let path = record_path(&base);
    let tampered = vec![b'X'; FIXED_RECORD.len()];
    let tampered_hook = tampered.clone();
    let outcome = create_with_hook(&request, &CancelFlag::new(), move |point| {
        if point == CreatePoint::AfterCommit {
            fs::write(&path, &tampered_hook).expect("tamper record");
        }
    });
    assert_eq!(outcome, FreshRootCreateOutcome::Indeterminate);
    assert_eq!(fs::read(record_path(&base)).expect("record"), tampered);
}
