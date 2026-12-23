use super::legacy_inventory_fixture::{
    assert_escaped_name, counts_equal, directory, entry, listing, names, regular, summary,
    summary_err, unique_directory, unique_name, untrusted,
};
use nekooffice_migration::legacy_inventory::LegacyInventorySummaryError as E;
use nekooffice_migration::legacy_inventory::{
    RootInventoryEntryKind, RootInventorySizeTotal, RootInventoryTruncation,
};

#[test]
fn empty_listing_maps_to_zero_counts_and_no_truncation() {
    let listing = listing(Vec::new(), None);
    let summary = summary(&listing);
    assert!(summary.entries().is_empty());
    assert_eq!(summary.entry_count(), 0);
    assert!(counts_equal(summary.type_counts(), [0; 8]));
    assert_eq!(summary.size_total(), RootInventorySizeTotal::Known(0));
    assert_eq!(summary.truncated(), None);
    assert!(!summary.order_is_partial());
}

#[test]
fn counts_recompute_all_eight_types_and_regular_file_sizes() {
    let entries = vec![
        directory(b"d"),
        regular(b"f1", 10),
        entry(b"s", RootInventoryEntryKind::Symlink, None),
        entry(b"p", RootInventoryEntryKind::Fifo, None),
        entry(b"q", RootInventoryEntryKind::Socket, None),
        entry(b"b", RootInventoryEntryKind::BlockDevice, None),
        entry(b"c", RootInventoryEntryKind::CharacterDevice, None),
        entry(b"u", RootInventoryEntryKind::Unknown, None),
        regular(b"f2", 5),
    ];
    let summary = summary(&listing(entries, None));
    assert!(counts_equal(
        summary.type_counts(),
        [1, 2, 1, 1, 1, 1, 1, 1]
    ));
    assert_eq!(summary.size_total(), RootInventorySizeTotal::Known(15));
    assert_eq!(summary.entry_count(), 9);
    assert_eq!(summary.truncated(), None);
    assert!(!summary.order_is_partial());
}

#[test]
fn entries_sort_by_raw_name_bytes_without_locale_rules() {
    let entries = vec![
        directory(b"b"),
        directory(b"A"),
        directory(b"a"),
        directory(b"\xFF"),
        directory("é".as_bytes()),
    ];
    let summary = summary(&listing(entries, None));
    assert_eq!(names(summary.entries()), vec!["A", "a", "b", "é", "\\xFF"]);
    assert_eq!(summary.entries()[3].display_name(), "é");
    assert_eq!(summary.entries()[4].display_name(), "\\xFF");
}

#[test]
fn display_names_use_the_shared_escaper_and_debug_never_exposes_raw_bytes() {
    let raw_names: Vec<Vec<u8>> = vec![
        b"nl\n".to_vec(),
        b"bs\\".to_vec(),
        "bidi\u{200E}".as_bytes().to_vec(),
        "c1\u{0080}".as_bytes().to_vec(),
        b"bad-\xFF".to_vec(),
        "plain-unicode-中文".as_bytes().to_vec(),
    ];
    let entries: Vec<_> = raw_names.iter().map(|bytes| directory(bytes)).collect();
    let listing = listing(entries, None);
    let summary = summary(&listing);
    for raw in &raw_names {
        let expected = assert_escaped_name(raw);
        assert!(
            summary
                .entries()
                .iter()
                .any(|entry| entry.display_name() == expected),
            "{expected:?}"
        );
    }
    let by_display: Vec<_> = names(summary.entries());
    assert!(by_display.contains(&"nl\\x0A"));
    assert!(by_display.contains(&"bs\\\\"));
    assert!(by_display.contains(&"bidi\\u{200E}"));
    assert!(by_display.contains(&"c1\\u{0080}"));
    assert!(by_display.contains(&"bad-\\xFF"));
    assert!(by_display.contains(&"plain-unicode-中文"));

    let debug = format!("{summary:?}");
    assert!(!debug.contains('\n'));
    assert!(!debug.contains('\u{200E}'));
    assert!(!debug.contains('\u{0080}'));
    assert!(!debug.contains('\u{FFFD}'));
    let entry_debug = format!("{:?}", summary.entries()[0]);
    assert!(!entry_debug.contains('\n'));
}

#[test]
fn size_total_overflow_is_preserved_without_panic() {
    let listing = listing(vec![regular(b"a", u64::MAX), regular(b"b", 1)], None);
    let summary = summary(&listing);
    assert_eq!(summary.size_total(), RootInventorySizeTotal::Overflow);
    assert_eq!(summary.type_counts().regular_files(), 2);
}

#[test]
fn truncation_states_and_partial_order_are_reported() {
    let full: Vec<_> = (0..32).map(|index| unique_directory(index, 4)).collect();
    let limited = summary(&listing(full, Some(RootInventoryTruncation::EntryLimit)));
    assert_eq!(
        limited.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    assert!(limited.order_is_partial());
    assert_eq!(limited.entry_count(), 32);
    assert_eq!(limited.type_counts().directories(), 32);

    let mut total_3842: Vec<_> = (0..15).map(|index| unique_directory(index, 255)).collect();
    total_3842.push(unique_directory(15, 17));
    let total_name = summary(&listing(
        total_3842,
        Some(RootInventoryTruncation::TotalNameBytes),
    ));
    assert_eq!(
        total_name.truncated(),
        Some(RootInventoryTruncation::TotalNameBytes)
    );
    assert!(total_name.order_is_partial());

    let name_too_long = summary(&listing(
        vec![directory(b"a")],
        Some(RootInventoryTruncation::EntryNameTooLong),
    ));
    assert_eq!(
        name_too_long.truncated(),
        Some(RootInventoryTruncation::EntryNameTooLong)
    );
    assert!(name_too_long.order_is_partial());

    let complete = summary(&listing(vec![directory(b"a")], None));
    assert_eq!(complete.truncated(), None);
    assert!(!complete.order_is_partial());
}

#[test]
fn exact_boundaries_are_accepted() {
    let thirty_two: Vec<_> = (0..32).map(|index| unique_directory(index, 4)).collect();
    assert_eq!(summary(&listing(thirty_two, None)).entry_count(), 32);

    let mut names_4096: Vec<_> = (0..16).map(|index| unique_directory(index, 255)).collect();
    names_4096.push(unique_directory(16, 16));
    let ok = summary(&listing(names_4096, None));
    assert_eq!(ok.entry_count(), 17);

    let max_name = summary(&listing(vec![directory(&[b'a'; 255])], None));
    assert_eq!(max_name.entries()[0].display_name().len(), 255);
}

#[test]
fn summary_rejects_malformed_listings_constructed_beyond_storage_checks() {
    // Over the entry limit.
    let too_many: Vec<_> = (0..33)
        .map(|index| {
            (
                unique_name(index, 4),
                RootInventoryEntryKind::Directory,
                None,
            )
        })
        .collect();
    assert_eq!(
        summary_err(&untrusted(too_many, None, RootInventorySizeTotal::Known(0))),
        E::TooManyEntries
    );

    // Over the total name byte limit with valid per-entry names.
    let mut over_total: Vec<_> = (0..16)
        .map(|index| {
            (
                unique_name(index, 255),
                RootInventoryEntryKind::Directory,
                None,
            )
        })
        .collect();
    over_total.push((unique_name(16, 17), RootInventoryEntryKind::Directory, None));
    assert_eq!(
        summary_err(&untrusted(
            over_total,
            None,
            RootInventorySizeTotal::Known(0)
        )),
        E::TotalNameBytesTooLong
    );

    // Single name over 255 bytes.
    assert_eq!(
        summary_err(&untrusted(
            vec![(vec![b'a'; 256], RootInventoryEntryKind::Directory, None)],
            None,
            RootInventorySizeTotal::Known(0),
        )),
        E::EntryNameTooLong
    );

    // Invalid raw name shapes.
    for bad in [b"".as_slice(), b"a\0b", b"a/b", b".", b".."] {
        assert_eq!(
            summary_err(&untrusted(
                vec![(bad.to_vec(), RootInventoryEntryKind::Directory, None)],
                None,
                RootInventorySizeTotal::Known(0),
            )),
            E::InvalidName,
            "{bad:?}"
        );
    }

    // Duplicate raw bytes.
    assert_eq!(
        summary_err(&untrusted(
            vec![
                (b"dup".to_vec(), RootInventoryEntryKind::Directory, None),
                (b"dup".to_vec(), RootInventoryEntryKind::Directory, None),
            ],
            None,
            RootInventorySizeTotal::Known(0),
        )),
        E::DuplicateName
    );

    // Kind/size contradictions.
    assert_eq!(
        summary_err(&untrusted(
            vec![(b"file".to_vec(), RootInventoryEntryKind::RegularFile, None)],
            None,
            RootInventorySizeTotal::Known(0),
        )),
        E::RegularFileSizeMissing
    );
    for kind in [
        RootInventoryEntryKind::Directory,
        RootInventoryEntryKind::Symlink,
        RootInventoryEntryKind::Fifo,
        RootInventoryEntryKind::Socket,
        RootInventoryEntryKind::BlockDevice,
        RootInventoryEntryKind::CharacterDevice,
        RootInventoryEntryKind::Unknown,
    ] {
        assert_eq!(
            summary_err(&untrusted(
                vec![(b"entry".to_vec(), kind, Some(1))],
                None,
                RootInventorySizeTotal::Known(1),
            )),
            E::NonRegularFileSizePresent,
            "{kind:?}"
        );
    }

    // Declared total contradicts the recomputed size sum in every direction.
    let regular_one = vec![(b"a".to_vec(), RootInventoryEntryKind::RegularFile, Some(5))];
    assert_eq!(
        summary_err(&untrusted(
            regular_one.clone(),
            None,
            RootInventorySizeTotal::Known(4),
        )),
        E::SizeTotalMismatch
    );
    assert_eq!(
        summary_err(&untrusted(
            regular_one.clone(),
            None,
            RootInventorySizeTotal::Overflow,
        )),
        E::SizeTotalMismatch
    );
    let overflowing = vec![
        (
            b"a".to_vec(),
            RootInventoryEntryKind::RegularFile,
            Some(u64::MAX),
        ),
        (b"b".to_vec(), RootInventoryEntryKind::RegularFile, Some(1)),
    ];
    assert_eq!(
        summary_err(&untrusted(
            overflowing,
            None,
            RootInventorySizeTotal::Known(0),
        )),
        E::SizeTotalMismatch
    );
    assert_eq!(
        summary_err(&untrusted(
            Vec::new(),
            None,
            RootInventorySizeTotal::Known(1),
        )),
        E::SizeTotalMismatch
    );
    assert_eq!(
        summary_err(&untrusted(
            Vec::new(),
            None,
            RootInventorySizeTotal::Overflow,
        )),
        E::SizeTotalMismatch
    );
}

#[test]
fn summary_rejects_contradictory_truncation_claims() {
    let two = vec![
        (b"a".to_vec(), RootInventoryEntryKind::Directory, None),
        (b"b".to_vec(), RootInventoryEntryKind::Directory, None),
    ];
    assert_eq!(
        summary_err(&untrusted(
            two,
            Some(RootInventoryTruncation::EntryLimit),
            RootInventorySizeTotal::Known(0),
        )),
        E::InconsistentTruncation
    );

    let mut total_3841: Vec<_> = (0..15)
        .map(|index| {
            (
                unique_name(index, 255),
                RootInventoryEntryKind::Directory,
                None,
            )
        })
        .collect();
    total_3841.push((unique_name(15, 16), RootInventoryEntryKind::Directory, None));
    assert_eq!(
        summary_err(&untrusted(
            total_3841,
            Some(RootInventoryTruncation::TotalNameBytes),
            RootInventorySizeTotal::Known(0),
        )),
        E::InconsistentTruncation
    );

    let mut full_32: Vec<_> = (0..15)
        .map(|index| {
            (
                unique_name(index, 255),
                RootInventoryEntryKind::Directory,
                None,
            )
        })
        .collect();
    for byte in b"0123456789abcdefg" {
        full_32.push((vec![*byte], RootInventoryEntryKind::Directory, None));
    }
    assert_eq!(full_32.len(), 32);
    assert_eq!(
        summary_err(&untrusted(
            full_32.clone(),
            Some(RootInventoryTruncation::TotalNameBytes),
            RootInventorySizeTotal::Known(0),
        )),
        E::InconsistentTruncation
    );
    assert_eq!(
        summary_err(&untrusted(
            full_32.clone(),
            Some(RootInventoryTruncation::EntryNameTooLong),
            RootInventorySizeTotal::Known(0),
        )),
        E::InconsistentTruncation
    );
    assert!(
        nekooffice_migration::legacy_inventory::LegacyInventorySummary::from_listing(&untrusted(
            full_32,
            Some(RootInventoryTruncation::EntryLimit),
            RootInventorySizeTotal::Known(0),
        ))
        .is_ok()
    );
}
