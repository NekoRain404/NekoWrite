use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::root_inventory::{
    RootInventoryEntryKind, RootInventoryFailure, RootInventorySizeTotal, RootInventoryTruncation,
};
use rustix::fs::FileType;
use rustix::io::Errno;

use crate::linux_root_inventory::directory::{
    EntryMetadata, collect_listing, metadata_from_mode_and_size,
};

use super::*;

fn ok_names(items: Vec<OsString>) -> impl Iterator<Item = Result<OsString, Errno>> {
    items.into_iter().map(Ok)
}

fn dir_meta() -> EntryMetadata {
    EntryMetadata {
        kind: RootInventoryEntryKind::Directory,
        size_bytes: None,
    }
}

fn file_meta(size: u64) -> EntryMetadata {
    EntryMetadata {
        kind: RootInventoryEntryKind::RegularFile,
        size_bytes: Some(size),
    }
}

fn short_names(count: usize) -> Vec<OsString> {
    (0..count)
        .map(|i| raw_name(format!("e{i:02}").as_bytes()))
        .collect()
}

#[test]
fn dot_entries_are_skipped_and_order_is_preserved() {
    let names = ok_names(vec![
        raw_name(b"."),
        raw_name(b"b"),
        raw_name(b".."),
        raw_name(b"a"),
    ]);
    let mut statted = Vec::new();
    let listing = collect_listing(names, |name| {
        statted.push(name.to_owned());
        Ok(dir_meta())
    })
    .expect("listing");
    assert_eq!(names_of(&listing), vec![b"b".to_vec(), b"a".to_vec()]);
    assert_eq!(
        statted,
        vec![OsString::from("b"), OsString::from("a")],
        "dot entries must never reach statat"
    );
    assert_eq!(listing.truncated(), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(0));
}

#[test]
fn exactly_32_entries_is_not_truncated() {
    let names = ok_names(short_names(32));
    let mut stat_calls = 0;
    let listing = collect_listing(names, |_| {
        stat_calls += 1;
        Ok(dir_meta())
    })
    .expect("listing");
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(listing.truncated(), None);
    assert_eq!(stat_calls, 32);
}

#[test]
fn entry_limit_triggers_on_33rd_non_dot_entry_without_stat() {
    let mut names = vec![raw_name(b"."), raw_name(b"..")];
    names.extend(short_names(32));
    names.push(raw_name(b"."));
    names.push(raw_name(b"overflow"));
    let mut statted = Vec::new();
    let listing = collect_listing(ok_names(names), |name| {
        statted.push(name.to_owned());
        Ok(dir_meta())
    })
    .expect("listing");
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    assert_eq!(statted.len(), 32, "the 33rd entry must not be statted");
    assert!(!statted.contains(&OsString::from("overflow")));
}

#[test]
fn entry_limit_has_priority_over_long_name_and_total_bytes() {
    let mut names = short_names(32);
    names.push(long_name(256, b'L'));
    let mut stat_calls = 0;
    let listing = collect_listing(ok_names(names), |_| {
        stat_calls += 1;
        Ok(dir_meta())
    })
    .expect("listing");
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    assert_eq!(stat_calls, 32);
}

#[test]
fn name_of_255_bytes_is_allowed_and_256_is_truncated_without_stat() {
    let allowed =
        collect_listing(ok_names(vec![long_name(255, b'A')]), |_| Ok(dir_meta())).expect("listing");
    assert_eq!(allowed.entries().len(), 1);
    assert_eq!(allowed.entries()[0].name().byte_len(), 255);
    assert_eq!(allowed.truncated(), None);

    let mut statted = Vec::new();
    let result = collect_listing(
        ok_names(vec![long_name(200, b'B'), long_name(256, b'C')]),
        |name| {
            statted.push(name.to_owned());
            Ok(dir_meta())
        },
    )
    .expect("listing");
    assert_eq!(result.entries().len(), 1);
    assert_eq!(
        result.truncated(),
        Some(RootInventoryTruncation::EntryNameTooLong)
    );
    assert_eq!(statted.len(), 1);
    assert_eq!(statted[0].as_bytes().len(), 200);
}

#[test]
fn exact_4096_name_bytes_is_not_truncated_and_4097_truncates() {
    let mut exact = Vec::new();
    for index in 0..16 {
        exact.push(long_name(255, b'A' + index));
    }
    exact.push(long_name(16, b'Z'));
    let exact_sum: usize = exact.iter().map(|name| name.as_bytes().len()).sum();
    assert_eq!(exact_sum, 4096);

    let listing = collect_listing(ok_names(exact.clone()), |_| Ok(dir_meta())).expect("listing");
    assert_eq!(listing.entries().len(), 17);
    assert_eq!(listing.truncated(), None);
    assert_eq!(name_bytes_sum(&listing), 4096);

    let mut with_extra = exact;
    with_extra.push(raw_name(b"!"));
    let mut stat_calls = 0;
    let listing = collect_listing(ok_names(with_extra), |_| {
        stat_calls += 1;
        Ok(dir_meta())
    })
    .expect("listing");
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::TotalNameBytes)
    );
    assert_eq!(listing.entries().len(), 17);
    assert_eq!(name_bytes_sum(&listing), 4096);
    assert_eq!(stat_calls, 17, "the triggering entry must not be statted");
}

#[test]
fn entry_name_too_long_has_priority_over_total_name_bytes() {
    let mut names = Vec::new();
    for index in 0..16 {
        names.push(long_name(255, b'A' + index));
    }
    names.push(long_name(256, b'L'));
    let listing = collect_listing(ok_names(names), |_| Ok(dir_meta())).expect("listing");
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::EntryNameTooLong),
        "single-name limit must win over the total-name-bytes limit"
    );
    assert_eq!(listing.entries().len(), 16);
}

#[test]
fn size_total_is_checked_and_overflow_is_reported_not_panicked() {
    let listing = collect_listing(ok_names(vec![raw_name(b"a"), raw_name(b"b")]), |index| {
        if index == OsStr::new("a") {
            Ok(file_meta(2))
        } else {
            Ok(file_meta(3))
        }
    })
    .expect("listing");
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(5));
    assert_eq!(
        listing.entries()[0].size_bytes(),
        Some(2),
        "only regular files carry a size"
    );

    let overflow = collect_listing(ok_names(vec![raw_name(b"a"), raw_name(b"b")]), |index| {
        if index == OsStr::new("a") {
            Ok(file_meta(u64::MAX))
        } else {
            Ok(file_meta(1))
        }
    })
    .expect("listing");
    assert_eq!(overflow.size_total(), RootInventorySizeTotal::Overflow);
    assert_eq!(overflow.entries()[0].size_bytes(), Some(u64::MAX));
}

#[test]
fn every_file_type_maps_and_only_regular_files_take_a_size() {
    let pairs = [
        (FileType::Directory, RootInventoryEntryKind::Directory),
        (FileType::RegularFile, RootInventoryEntryKind::RegularFile),
        (FileType::Symlink, RootInventoryEntryKind::Symlink),
        (FileType::Fifo, RootInventoryEntryKind::Fifo),
        (FileType::Socket, RootInventoryEntryKind::Socket),
        (FileType::BlockDevice, RootInventoryEntryKind::BlockDevice),
        (
            FileType::CharacterDevice,
            RootInventoryEntryKind::CharacterDevice,
        ),
        (FileType::Unknown, RootInventoryEntryKind::Unknown),
    ];
    for (file_type, expected_kind) in pairs {
        let metadata =
            metadata_from_mode_and_size(file_type.as_raw_mode() | 0o644, 123).expect("metadata");
        assert_eq!(metadata.kind, expected_kind, "{file_type:?}");
        let expected_size = match expected_kind {
            RootInventoryEntryKind::RegularFile => Some(123),
            _ => None,
        };
        assert_eq!(metadata.size_bytes, expected_size, "{file_type:?}");
    }
    assert_eq!(
        metadata_from_mode_and_size(FileType::RegularFile.as_raw_mode(), -1).err(),
        Some(RootInventoryFailure::Unavailable),
        "negative regular-file size must fail closed"
    );
}

#[test]
fn readdir_error_returns_unavailable_not_a_partial_listing() {
    let mut statted = Vec::new();
    let items = vec![Ok(raw_name(b"a")), Err(Errno::IO)];
    let result = collect_listing(items.into_iter(), |name| {
        statted.push(name.to_owned());
        Ok(dir_meta())
    });
    assert_eq!(result.err(), Some(RootInventoryFailure::Unavailable));
    assert_eq!(statted.len(), 1);
}

#[test]
fn statat_error_returns_unavailable_not_a_partial_listing() {
    let mut statted = Vec::new();
    let result = collect_listing(ok_names(vec![raw_name(b"a"), raw_name(b"b")]), |name| {
        statted.push(name.to_owned());
        if name == OsStr::new("a") {
            Ok(dir_meta())
        } else {
            Err(RootInventoryFailure::Unavailable)
        }
    });
    assert_eq!(result.err(), Some(RootInventoryFailure::Unavailable));
    assert_eq!(statted.len(), 2);
}

#[test]
fn invalid_and_duplicate_names_fail_closed() {
    for invalid in [b"".as_slice(), b"a/b", b"a\0b"] {
        let mut stat_calls = 0;
        let result = collect_listing(ok_names(vec![raw_name(invalid)]), |_| {
            stat_calls += 1;
            Ok(dir_meta())
        });
        assert_eq!(
            result.err(),
            Some(RootInventoryFailure::Unavailable),
            "{invalid:?}"
        );
        assert_eq!(stat_calls, 0, "invalid name must not be statted");
    }
    let result = collect_listing(ok_names(vec![raw_name(b"a"), raw_name(b"a")]), |_| {
        Ok(dir_meta())
    });
    assert_eq!(
        result.err(),
        Some(RootInventoryFailure::Unavailable),
        "duplicate entries must be rejected by storage validation"
    );
}
