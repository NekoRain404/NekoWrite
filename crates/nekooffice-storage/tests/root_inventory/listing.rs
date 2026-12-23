use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use nekooffice_storage::root_inventory::{
    ROOT_INVENTORY_MAX_ENTRIES, RootInventoryEntry, RootInventoryEntryKind, RootInventoryListing,
    RootInventoryListingError, RootInventoryName, RootInventorySizeTotal, RootInventoryTruncation,
};

fn os(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

fn name(bytes: &[u8]) -> RootInventoryName {
    RootInventoryName::new(os(bytes)).expect("valid test name")
}

fn entry(bytes: &[u8], kind: RootInventoryEntryKind, size: Option<u64>) -> RootInventoryEntry {
    RootInventoryEntry::new(name(bytes), kind, size).expect("valid test entry")
}

fn directory(bytes: &[u8]) -> RootInventoryEntry {
    entry(bytes, RootInventoryEntryKind::Directory, None)
}

fn regular(bytes: &[u8], size: u64) -> RootInventoryEntry {
    entry(bytes, RootInventoryEntryKind::RegularFile, Some(size))
}

fn unique_padded(index: usize, len: usize) -> RootInventoryEntry {
    let prefix = format!("e{index:02}-");
    let mut bytes = prefix.into_bytes();
    assert!(bytes.len() <= len);
    bytes.resize(len, b'x');
    directory(&bytes)
}

#[test]
fn empty_listing_has_zero_total_and_no_truncation() {
    let listing = RootInventoryListing::new(Vec::new(), None).expect("empty valid");
    assert!(listing.entries().is_empty());
    assert_eq!(listing.truncated(), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(0));
    assert_eq!(
        listing,
        RootInventoryListing::new(Vec::new(), None).expect("deterministic")
    );
}

#[test]
fn entry_limit_is_thirty_two_with_exact_and_over_boundaries() {
    let entries: Vec<_> = (0..32).map(|index| unique_padded(index, 4)).collect();
    let exact = RootInventoryListing::new(entries.clone(), None).expect("32 entries allowed");
    assert_eq!(exact.entries().len(), ROOT_INVENTORY_MAX_ENTRIES);
    let with_limit =
        RootInventoryListing::new(entries.clone(), Some(RootInventoryTruncation::EntryLimit))
            .expect("32 entries plus more may truncate");
    assert_eq!(
        with_limit.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    let mut over = entries;
    over.push(directory(b"overflow"));
    assert_eq!(
        RootInventoryListing::new(over, None),
        Err(RootInventoryListingError::TooManyEntries)
    );
}

#[test]
fn total_name_bytes_accepts_exactly_4096_and_rejects_4097() {
    let mut entries: Vec<_> = (0..16).map(|index| unique_padded(index, 255)).collect();
    entries.push(unique_padded(16, 16));
    let listing = RootInventoryListing::new(entries.clone(), None).expect("4096 allowed");
    assert_eq!(
        listing
            .entries()
            .iter()
            .map(|entry| entry.name().byte_len())
            .sum::<usize>(),
        4096
    );
    entries.push(directory(b"z"));
    assert_eq!(
        RootInventoryListing::new(entries, None),
        Err(RootInventoryListingError::TotalNameBytesTooLong)
    );
}

#[test]
fn entry_name_boundary_is_255_accepted_and_256_rejected() {
    let max = name(&[b'a'; 255]);
    assert_eq!(max.byte_len(), 255);
    assert!(RootInventoryName::new(os(&[b'a'; 256])).is_err());

    let untrusted = RootInventoryListing::from_untrusted_parts(
        vec![(os(&[b'a'; 256]), RootInventoryEntryKind::Directory, None)],
        None,
        RootInventorySizeTotal::Known(0),
    );
    assert_eq!(
        RootInventoryListing::new(untrusted.entries().to_vec(), None),
        Err(RootInventoryListingError::EntryNameTooLong)
    );
}

#[test]
fn duplicate_raw_names_are_rejected() {
    assert_eq!(
        RootInventoryListing::new(vec![directory(b"dup"), directory(b"dup")], None),
        Err(RootInventoryListingError::DuplicateName)
    );
    let first = directory(b"\xFF");
    let second = directory(b"\xFF");
    assert_eq!(
        RootInventoryListing::new(vec![first, second], None),
        Err(RootInventoryListingError::DuplicateName)
    );
    // Different raw bytes never collide even when they look alike after lossy
    // conversion.
    let lossy_a = directory(b"\xFF");
    let lossy_b = directory(b"\xFE");
    assert!(RootInventoryListing::new(vec![lossy_a, lossy_b], None).is_ok());
}

#[test]
fn malformed_entries_are_rejected_by_the_listing_constructor() {
    let bad_name = RootInventoryListing::from_untrusted_parts(
        vec![(os(b"a/b"), RootInventoryEntryKind::Directory, None)],
        None,
        RootInventorySizeTotal::Known(0),
    );
    assert_eq!(
        RootInventoryListing::new(bad_name.entries().to_vec(), None),
        Err(RootInventoryListingError::InvalidName)
    );
    let missing_size = RootInventoryListing::from_untrusted_parts(
        vec![(os(b"file"), RootInventoryEntryKind::RegularFile, None)],
        None,
        RootInventorySizeTotal::Known(0),
    );
    assert_eq!(
        RootInventoryListing::new(missing_size.entries().to_vec(), None),
        Err(RootInventoryListingError::RegularFileSizeMissing)
    );
    let unexpected_size = RootInventoryListing::from_untrusted_parts(
        vec![(os(b"dir"), RootInventoryEntryKind::Directory, Some(1))],
        None,
        RootInventorySizeTotal::Known(0),
    );
    assert_eq!(
        RootInventoryListing::new(unexpected_size.entries().to_vec(), None),
        Err(RootInventoryListingError::NonRegularFileSizePresent)
    );
}

#[test]
fn size_total_uses_checked_add_and_overflow_is_a_state() {
    let listing = RootInventoryListing::new(vec![regular(b"a", 5), regular(b"b", 7)], None)
        .expect("valid regular listing");
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(12));

    let overflow = RootInventoryListing::new(vec![regular(b"a", u64::MAX), regular(b"b", 1)], None)
        .expect("overflow is represented, not a panic");
    assert_eq!(overflow.size_total(), RootInventorySizeTotal::Overflow);

    let exact = vec![regular(b"only", 9)];
    assert_eq!(
        RootInventoryListing::from_parts(exact.clone(), None, RootInventorySizeTotal::Known(9))
            .expect("matching known total")
            .size_total(),
        RootInventorySizeTotal::Known(9)
    );
    assert_eq!(
        RootInventoryListing::from_parts(exact.clone(), None, RootInventorySizeTotal::Known(10)),
        Err(RootInventoryListingError::SizeTotalMismatch)
    );
    assert_eq!(
        RootInventoryListing::from_parts(exact.clone(), None, RootInventorySizeTotal::Overflow),
        Err(RootInventoryListingError::SizeTotalMismatch)
    );

    let overflowing = vec![regular(b"a", u64::MAX), regular(b"b", 1)];
    assert_eq!(
        RootInventoryListing::from_parts(
            overflowing.clone(),
            None,
            RootInventorySizeTotal::Overflow
        )
        .expect("matching overflow")
        .size_total(),
        RootInventorySizeTotal::Overflow
    );
    assert_eq!(
        RootInventoryListing::from_parts(overflowing, None, RootInventorySizeTotal::Known(0)),
        Err(RootInventoryListingError::SizeTotalMismatch)
    );
}

#[test]
fn truncation_must_match_the_frozen_priority_rules() {
    // EntryLimit requires exactly 32 listed entries.
    let thirty_one: Vec<_> = (0..31).map(|index| unique_padded(index, 4)).collect();
    assert_eq!(
        RootInventoryListing::new(thirty_one, Some(RootInventoryTruncation::EntryLimit)),
        Err(RootInventoryListingError::InconsistentTruncation)
    );
    let thirty_two: Vec<_> = (0..32).map(|index| unique_padded(index, 4)).collect();
    assert!(
        RootInventoryListing::new(
            thirty_two.clone(),
            Some(RootInventoryTruncation::TotalNameBytes)
        )
        .is_err()
    );
    assert!(
        RootInventoryListing::new(
            thirty_two.clone(),
            Some(RootInventoryTruncation::EntryNameTooLong)
        )
        .is_err()
    );

    // TotalNameBytes needs fewer than 32 entries and at least 4096 - 255 + 1
    // listed name bytes because the next valid name is at most 255 bytes.
    let mut total_3841: Vec<_> = (0..15).map(|index| unique_padded(index, 255)).collect();
    total_3841.push(unique_padded(15, 16));
    assert_eq!(
        RootInventoryListing::new(
            total_3841.clone(),
            Some(RootInventoryTruncation::TotalNameBytes)
        ),
        Err(RootInventoryListingError::InconsistentTruncation)
    );
    let mut total_3842: Vec<_> = (0..15).map(|index| unique_padded(index, 255)).collect();
    total_3842.push(unique_padded(15, 17));
    assert_eq!(
        RootInventoryListing::new(
            total_3842.clone(),
            Some(RootInventoryTruncation::TotalNameBytes)
        )
        .expect("3842 can be pushed over by a 255-byte name")
        .truncated(),
        Some(RootInventoryTruncation::TotalNameBytes)
    );
    assert!(
        RootInventoryListing::new(
            total_3842.clone(),
            Some(RootInventoryTruncation::EntryNameTooLong)
        )
        .is_ok()
    );
    assert!(RootInventoryListing::new(total_3842, None).is_ok());

    // EntryNameTooLong is valid for fewer than 32 entries with room left.
    let short = vec![directory(b"a")];
    assert!(
        RootInventoryListing::new(
            short.clone(),
            Some(RootInventoryTruncation::EntryNameTooLong)
        )
        .is_ok()
    );
    // 32 entries plus a 3842-byte total may only truncate on EntryLimit.
    let mut full_32: Vec<_> = (0..15).map(|index| unique_padded(index, 255)).collect();
    let singles: Vec<u8> = b"0123456789abcdefg".to_vec();
    for byte in singles {
        full_32.push(directory(&[byte]));
    }
    assert_eq!(full_32.len(), 32);
    assert_eq!(
        RootInventoryListing::new(full_32, Some(RootInventoryTruncation::TotalNameBytes)),
        Err(RootInventoryListingError::InconsistentTruncation)
    );
}

#[test]
fn listing_debug_does_not_leak_raw_names() {
    let listing = RootInventoryListing::new(vec![directory(b"secret-listing-sentinel-\xFF")], None)
        .expect("valid listing");
    let debug = format!("{listing:?}");
    assert!(!debug.contains("secret"));
    assert!(!debug.contains('\u{FFFD}'));
}
