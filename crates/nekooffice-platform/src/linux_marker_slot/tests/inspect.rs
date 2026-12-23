use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;

use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerInspectOutcome, MarkerSlotFailure,
};
use rustix::fs::{CWD, Mode, mkfifoat};
use rustix::process::geteuid;

use super::*;

fn marker_path(base: &std::path::Path) -> PathBuf {
    base.join(MIGRATION_MARKER_LEAF)
}

fn bind_unix_socket(dir: &std::path::Path, name: &str) -> Option<UnixListener> {
    if let Ok(handle) = fs::File::open(dir) {
        let via_fd = PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd())).join(name);
        if let Ok(listener) = UnixListener::bind(&via_fd) {
            return Some(listener);
        }
    }
    match UnixListener::bind(dir.join(name)) {
        Ok(listener) => Some(listener),
        Err(error) => {
            eprintln!("blocked: unix socket bind failed for fixture: {error}");
            None
        }
    }
}

#[test]
fn absent_and_regular_boundaries_are_read_exactly() {
    let fixture = Fixture::new("regular-bounds");
    let base = fixture.base("base");
    assert_eq!(
        inspect(&base).expect("inspect absent"),
        MarkerInspectOutcome::Absent
    );

    fs::write(marker_path(&base), b"").expect("write empty marker");
    assert_eq!(
        present_bytes(expect_outcome(inspect(&base))),
        Vec::<u8>::new(),
        "an empty marker is present zero bytes, never absent"
    );

    let one = [0u8];
    fs::write(marker_path(&base), one).expect("write one byte");
    assert_eq!(present_bytes(expect_outcome(inspect(&base))), one.to_vec());

    let opaque: Vec<u8> = (0..300u32)
        .map(|index| (index.wrapping_mul(37) % 256) as u8)
        .collect();
    fs::write(marker_path(&base), opaque.as_slice()).expect("write opaque bytes");
    assert_eq!(
        present_bytes(expect_outcome(inspect(&base))),
        opaque,
        "platform copies opaque bytes verbatim"
    );

    let max_bytes = vec![0xA5u8; MIGRATION_MARKER_MAX_FILE_BYTES];
    fs::write(marker_path(&base), max_bytes.as_slice()).expect("write MAX marker");
    assert_eq!(present_bytes(expect_outcome(inspect(&base))), max_bytes);

    let overlong = vec![0x5Au8; MIGRATION_MARKER_MAX_FILE_BYTES + 1];
    fs::write(marker_path(&base), overlong.as_slice()).expect("write MAX+1 marker");
    assert_eq!(expect_failure(inspect(&base)), MarkerSlotFailure::Oversized);
}

#[test]
fn leaf_types_other_than_regular_are_rejected_without_following_or_blocking() {
    let fixture = Fixture::new("leaf-types");
    let base = fixture.base("base");

    fs::write(fixture.path("target.bin"), b"target").expect("write symlink target");
    symlink(fixture.path("target.bin"), marker_path(&base)).expect("symlink marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::UnsafePath
    );
    fs::remove_file(marker_path(&base)).expect("remove symlink");
    symlink(fixture.path("missing-target"), marker_path(&base)).expect("dangling symlink marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::UnsafePath
    );
    fs::remove_file(marker_path(&base)).expect("remove dangling symlink");

    fs::create_dir(marker_path(&base)).expect("directory marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::NotRegular
    );
    fs::remove_dir(marker_path(&base)).expect("remove directory marker");

    mkfifoat(CWD, marker_path(&base), Mode::RUSR | Mode::WUSR).expect("create FIFO marker");
    assert_eq!(
        expect_failure(inspect(&base)),
        MarkerSlotFailure::NotRegular
    );
    fs::remove_file(marker_path(&base)).expect("remove FIFO marker");

    if let Some(_listener) = bind_unix_socket(&base, MIGRATION_MARKER_LEAF) {
        assert_eq!(
            expect_failure(inspect(&base)),
            MarkerSlotFailure::NotRegular
        );
        fs::remove_file(marker_path(&base)).expect("remove socket marker");
    }
}

#[test]
fn unreadable_regular_marker_is_permission_denied_unless_root() {
    let fixture = Fixture::new("marker-permission");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"opaque marker").expect("write marker");
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o000)).expect("chmod marker");
    if geteuid().as_raw() == 0 {
        let _ = fs::set_permissions(&marker, fs::Permissions::from_mode(0o600));
        eprintln!("blocked: running as root, leaf permission denial cannot be triggered");
        return;
    }
    let failure = expect_failure(inspect(&base));
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).expect("restore marker");
    assert_eq!(failure, MarkerSlotFailure::PermissionDenied);
}

#[test]
fn inspect_is_read_only_and_preserves_sentinels_and_bytes() {
    let fixture = Fixture::new("snapshot");
    let base = fixture.base("base");
    fs::write(marker_path(&base), b"marker-bytes\0\xFF").expect("write marker");
    fs::write(base.join("before.bin"), b"before sentinel").expect("write before sentinel");
    fs::write(base.join("after.bin"), b"after sentinel").expect("write after sentinel");
    fs::write(fixture.path("outside.bin"), b"outside sentinel").expect("write outside");
    symlink(fixture.path("outside.bin"), base.join("link")).expect("sentinel symlink");
    let before = snapshot_tree(fixture.root());

    let bytes = present_bytes(expect_outcome(inspect(&base)));
    assert_eq!(bytes, b"marker-bytes\0\xFF".to_vec());
    assert_eq!(
        present_bytes(expect_outcome(inspect(&base))),
        b"marker-bytes\0\xFF".to_vec()
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(
        fs::read(marker_path(&base)).expect("marker bytes"),
        b"marker-bytes\0\xFF"
    );
}
