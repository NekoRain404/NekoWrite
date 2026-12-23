use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use nekooffice_storage::migration_marker::{MarkerInspectOutcome, MarkerSlotFailure};
use rustix::process::geteuid;

use super::*;

#[test]
fn base_missing_file_symlinks_and_ancestors_are_classified_for_both_operations() {
    let fixture = Fixture::new("base-classes");

    let missing = fixture.path("missing").join("nested");
    assert_eq!(
        expect_failure(inspect(&missing)),
        MarkerSlotFailure::BaseMissing
    );
    assert_eq!(bind_failure(&missing), MarkerSlotFailure::BaseMissing);

    let file_base = fixture.path("file-base");
    fs::write(&file_base, b"plain file").expect("write file base");
    assert_eq!(
        expect_failure(inspect(&file_base)),
        MarkerSlotFailure::BaseNotDirectory
    );
    assert_eq!(
        bind_failure(&file_base),
        MarkerSlotFailure::BaseNotDirectory
    );

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final symlink");
    assert_eq!(
        expect_failure(inspect(&final_link)),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(bind_failure(&final_link), MarkerSlotFailure::UnsafePath);

    let dangling = fixture.path("dangling-link");
    symlink("no-such-target", &dangling).expect("dangling symlink");
    assert_eq!(
        expect_failure(inspect(&dangling)),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(bind_failure(&dangling), MarkerSlotFailure::UnsafePath);

    let ancestor = fixture.path("ancestor-link");
    symlink(&real, &ancestor).expect("ancestor symlink");
    let through_ancestor = ancestor.join("sub");
    assert_eq!(
        expect_failure(inspect(&through_ancestor)),
        MarkerSlotFailure::UnsafePath
    );
    assert_eq!(
        bind_failure(&through_ancestor),
        MarkerSlotFailure::UnsafePath
    );
    assert!(!real.join("sub").join("nekooffice.migration").exists());
    assert!(!real.join("nekooffice.migration").exists());
}

#[test]
fn permission_denied_base_is_classified_or_reported_blocked_as_root() {
    let fixture = Fixture::new("permission");
    let denied = fixture.dir("denied");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000))
        .expect("remove directory permissions");
    if geteuid().as_raw() == 0 {
        let _ = fs::set_permissions(&denied, fs::Permissions::from_mode(0o700));
        eprintln!("blocked: running as root, base permission denial cannot be triggered");
        return;
    }
    let inspected = expect_failure(inspect(&denied));
    let bound = bind_failure(&denied);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700))
        .expect("restore directory permissions");
    assert_eq!(inspected, MarkerSlotFailure::PermissionDenied);
    assert_eq!(bound, MarkerSlotFailure::PermissionDenied);
    assert!(!denied.join("nekooffice.migration").exists());
}

#[test]
fn empty_base_is_absent_and_bind_creates_nothing() {
    let fixture = Fixture::new("empty-base");
    let base = fixture.base("empty");
    let sentinel = base.join("sentinel.bin");
    fs::write(&sentinel, b"sentinel\0\xFF").expect("write sentinel");
    let before = snapshot_tree(fixture.root());

    let request = request_for(&base);
    assert_eq!(
        port().inspect(&request).expect("inspect empty base"),
        MarkerInspectOutcome::Absent
    );
    let bound = port().bind_commit_port(&request).expect("bind empty base");
    drop(bound);
    assert_eq!(
        port().inspect(&request).expect("inspect after bind"),
        MarkerInspectOutcome::Absent
    );
    assert!(!base.join("nekooffice.migration").exists());
    assert_eq!(snapshot_tree(fixture.root()), before);
}
