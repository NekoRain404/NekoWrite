use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootGuardState, FreshRootObserveOutcome, FreshRootPort,
    FreshRootRecordObservation, ROOT_RECORD_LEAF,
};
use rustix::io::Errno;

use crate::linux_fresh_root::observe::{ObservePoint, observe_with_hook};
use crate::linux_fresh_root::{BaseOpenFailure, classify_base_open};

use super::*;

#[test]
fn observe_new_root_is_observed_without_confirming_durability() {
    let fixture = Fixture::new("observe-ok");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let created = created_observation(port().create(&request, &CancelFlag::new()));
    let observed = match port().observe(&request) {
        FreshRootObserveOutcome::Observed(observation) => observation,
        other => panic!("expected Observed, got {other:?}"),
    };
    assert_eq!(observed.entries(), created.entries());
    assert_eq!(observed.record(), created.record());
    assert_eq!(observed.guards(), [FreshRootGuardState::Absent; 2]);
    assert_eq!(observed.directory(), created.directory());
    assert!(!observed.base_sync_confirmed());
    assert!(!observed.commit_confirmed());
    let FreshRootRecordObservation::Present(file) = observed.record() else {
        panic!("record must be present");
    };
    assert!(file.regular());
    assert_eq!(file.bytes(), FIXED_RECORD);
}

#[test]
fn observe_does_not_write_or_change_entries_mtime_or_bytes() {
    let fixture = Fixture::new("observe-readonly");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let _ = created_observation(port().create(&request, &CancelFlag::new()));
    let target = target_path(&base);
    let record = record_path(&base);
    let target_meta = fs::symlink_metadata(&target).expect("target metadata");
    let record_meta = fs::symlink_metadata(&record).expect("record metadata");
    let before_tree = snapshot_tree(&fixture.root);
    let outcome = port().observe(&request);
    assert!(matches!(outcome, FreshRootObserveOutcome::Observed(_)));
    let target_after = fs::symlink_metadata(&target).expect("target metadata after");
    let record_after = fs::symlink_metadata(&record).expect("record metadata after");
    assert_eq!(
        (target_meta.mtime(), target_meta.mtime_nsec()),
        (target_after.mtime(), target_after.mtime_nsec())
    );
    assert_eq!(
        (record_meta.mtime(), record_meta.mtime_nsec()),
        (record_after.mtime(), record_after.mtime_nsec())
    );
    assert_eq!(snapshot_tree(&fixture.root), before_tree);
}

#[test]
fn observe_rejects_missing_or_unsafe_base_and_missing_target() {
    let fixture = Fixture::new("observe-base");
    let absent = fixture.path("absent");
    let request = request_for(&absent, FIXED_RECORD);
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    let file_base = fixture.path("file-base");
    fs::write(&file_base, b"file").expect("write file base");
    let request = request_for(&file_base, FIXED_RECORD);
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    let real = fixture.path("real");
    fs::create_dir(&real).expect("real dir");
    let link = fixture.path("link");
    symlink(&real, &link).expect("symlink base");
    let request = request_for(&link, FIXED_RECORD);
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
}

#[test]
fn observe_rejects_guards_extra_entries_and_corrupt_records() {
    let fixture = Fixture::new("observe-conflict");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let _ = created_observation(port().create(&request, &CancelFlag::new()));

    fs::write(base.join(GUARD_LEGACY), b"late guard").expect("late guard");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(base.join(GUARD_LEGACY)).expect("remove guard");

    let extra = target_path(&base).join("extra.bin");
    fs::write(&extra, b"extra").expect("extra entry");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(&extra).expect("remove extra");

    let record = record_path(&base);
    let corrupt = vec![b'Z'; FIXED_RECORD.len()];
    fs::write(&record, &corrupt).expect("corrupt record");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(&record).expect("remove corrupt record");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    fs::create_dir(&record).expect("record directory");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_dir(&record).expect("remove record directory");

    symlink("missing-target", &record).expect("record symlink");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::remove_file(&record).expect("remove symlink");

    fs::write(&record, FIXED_RECORD).expect("restore record");
    assert!(matches!(
        port().observe(&request),
        FreshRootObserveOutcome::Observed(_)
    ));
}

#[test]
fn record_size_boundary_accepts_4112_and_rejects_4113() {
    let fixture = Fixture::new("record-boundary");
    let base = fixture.base();
    let record = vec![0x5a; 4112];
    let request = request_for(&base, &record);
    let observation = created_observation(port().create(&request, &CancelFlag::new()));
    let FreshRootRecordObservation::Present(file) = observation.record() else {
        panic!("record present");
    };
    assert_eq!(file.bytes().len(), 4112);
    assert_eq!(file.bytes(), record.as_slice());
    assert_eq!(fs::read(record_path(&base)).expect("record").len(), 4112);
    assert!(matches!(
        port().observe(&request),
        FreshRootObserveOutcome::Observed(_)
    ));

    let overlong = vec![0x5a; 4113];
    fs::write(record_path(&base), &overlong).expect("overlong record");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );

    let mismatched = vec![0x6b; 4112];
    fs::write(record_path(&base), &mismatched).expect("mismatched record");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
}

#[test]
fn observe_rejects_changed_permissions_and_replaced_directory() {
    let fixture = Fixture::new("observe-dir");
    let base = fixture.base();
    let request = request_for(&base, FIXED_RECORD);
    let _ = created_observation(port().create(&request, &CancelFlag::new()));
    let target = target_path(&base);
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).expect("chmod target");
    assert_eq!(
        port().observe(&request),
        FreshRootObserveOutcome::Indeterminate
    );
    fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("restore target");

    let moved = base.join("observe-moved");
    let moved_hook = moved.clone();
    let outcome = observe_with_hook(&request, move |point| {
        if point == ObservePoint::AfterOpenTarget {
            fs::rename(&target, &moved_hook).expect("move target");
            fs::create_dir(&target).expect("replace target");
            fs::set_permissions(&target, fs::Permissions::from_mode(0o700))
                .expect("replacement mode");
        }
    });
    assert_eq!(outcome, FreshRootObserveOutcome::Indeterminate);
    assert!(moved.join(ROOT_RECORD_LEAF).is_file());
}

#[test]
fn classifies_unconstructible_base_open_errnos_without_faking_io() {
    // Real ENOSYS (old kernel without openat2), ENOTSUP filesystem and EIO are
    // not safely constructible in this environment; the pure mapping is tested
    // directly instead of forging an OS failure.
    assert_eq!(
        classify_base_open(Errno::NOSYS),
        BaseOpenFailure::Unsupported
    );
    assert_eq!(
        classify_base_open(Errno::INVAL),
        BaseOpenFailure::Unsupported
    );
    assert_eq!(
        classify_base_open(Errno::OPNOTSUPP),
        BaseOpenFailure::Unsupported
    );
    assert_eq!(classify_base_open(Errno::LOOP), BaseOpenFailure::UnsafeBase);
    assert_eq!(
        classify_base_open(Errno::ACCESS),
        BaseOpenFailure::PermissionDenied
    );
    assert_eq!(
        classify_base_open(Errno::PERM),
        BaseOpenFailure::PermissionDenied
    );
    assert_eq!(classify_base_open(Errno::NOENT), BaseOpenFailure::Missing);
    assert_eq!(
        classify_base_open(Errno::NOTDIR),
        BaseOpenFailure::NotDirectory
    );
    assert_eq!(classify_base_open(Errno::IO), BaseOpenFailure::Unavailable);
}
