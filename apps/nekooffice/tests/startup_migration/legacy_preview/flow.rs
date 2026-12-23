use super::super::*;
use super::support::*;
use super::{wait_absent, wait_present};

use nekooffice_migration::RootInventoryEntryKind;

const TYPES_ALL: &str = "Listed types: directories 1, regular files 2, symlinks 1, FIFOs 1, sockets 1, block devices 1, character devices 1, unknown 1";

fn all_kinds_listing() -> Vec<nekooffice_migration::RootInventoryEntry> {
    vec![
        special(b"blk", RootInventoryEntryKind::BlockDevice),
        special(b"chr", RootInventoryEntryKind::CharacterDevice),
        directory(b"dir"),
        regular(b"file.txt", 10),
        special(b"link", RootInventoryEntryKind::Symlink),
        special(b"pipe", RootInventoryEntryKind::Fifo),
        special(b"sock", RootInventoryEntryKind::Socket),
        special(b"unk", RootInventoryEntryKind::Unknown),
        regular(b"zfile", 5),
    ]
}

#[test]
fn running_surface_has_exact_copy_and_only_close_then_result_maps_all_eight_types()
-> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Blocked {
        gate: gate.clone(),
        reply: Reply::Listing(listing(all_kinds_listing(), None)),
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert!(port.wait_calls(1, Duration::from_secs(5)));
    app.settle();
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert_eq!(view_text(&app, PREVIEW_TITLE), TITLE_TEXT);
    assert_eq!(view_text(&app, PREVIEW_NOTE), NOTE_TEXT);
    assert_eq!(view_text(&app, PREVIEW_ROOT_LABEL), ROOT_LABEL_TEXT);
    assert_eq!(view_text(&app, PREVIEW_ROOT), LEGACY_ROOT_RAW);
    assert_eq!(view_text(&app, PREVIEW_BOUNDARY), BOUNDARY_TEXT);
    assert_eq!(
        view_text(&app, PREVIEW_RUNNING_MESSAGE),
        RUNNING_MESSAGE_TEXT
    );
    assert_eq!(view_text(&app, PREVIEW_RUNNING_NOTE), RUNNING_NOTE_TEXT);
    assert!(app.screen().matches(PREVIEW_CLOSE)?);
    assert!(
        !app.screen().matches(PREVIEW_CANCEL)?,
        "running surface keeps only Close"
    );
    assert!(
        !app.screen().matches(PREVIEW_RETRY)?,
        "running surface has no Retry"
    );
    assert!(!app.screen().matches(PREVIEW_ERROR)?);
    assert_eq!(
        port.request_roots(),
        vec![LEGACY_ROOT_RAW.as_bytes().to_vec()],
        "one port call with the raw legacy root"
    );
    assert_eq!(
        port.requests()[0].root_escaped_display(),
        LEGACY_ROOT_RAW,
        "request display uses the shared escaper"
    );
    assert_eq!(probe.calls(), 3, "preview never reruns the read-only check");

    gate.release();
    wait_until(
        &mut app,
        |app| view_text(app, PREVIEW_COUNT) == "Top-level entries listed: 9",
        "summary result",
    )?;
    assert!(!app.screen().matches(PREVIEW_RUNNING_MESSAGE)?);
    assert!(!app.screen().matches(PREVIEW_RUNNING_NOTE)?);
    assert_eq!(view_text(&app, PREVIEW_TITLE), TITLE_TEXT);
    assert_eq!(view_text(&app, PREVIEW_NOTE), NOTE_TEXT);
    assert_eq!(view_text(&app, PREVIEW_ROOT_LABEL), ROOT_LABEL_TEXT);
    assert_eq!(view_text(&app, PREVIEW_ROOT), LEGACY_ROOT_RAW);
    assert_eq!(view_text(&app, PREVIEW_BOUNDARY), BOUNDARY_TEXT);
    assert_eq!(
        view_text(&app, PREVIEW_COUNT),
        "Top-level entries listed: 9"
    );
    assert_eq!(view_text(&app, PREVIEW_TYPES), TYPES_ALL);
    assert_eq!(
        view_text(&app, PREVIEW_SIZE),
        "Listed regular-file sizes (metadata only; contents not read): 15 bytes"
    );
    assert_eq!(view_text(&app, PREVIEW_SYMLINK_NOTE), SYMLINK_NOTE_TEXT);
    assert_eq!(view_text(&app, PREVIEW_SPECIAL_NOTE), SPECIAL_NOTE_TEXT);
    assert!(!app.screen().matches(PREVIEW_EMPTY)?);
    assert!(!app.screen().matches(PREVIEW_TRUNCATED)?);
    assert!(app.screen().matches(PREVIEW_ENTRIES)?);
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    assert!(app.screen().matches(PREVIEW_CANCEL)?);
    assert!(app.screen().matches(PREVIEW_CLOSE)?);
    assert_eq!(
        port.calls(),
        1,
        "preview completion must not call the port again"
    );

    let expected = [
        ("blk", "block device (not opened)", "Size: not shown"),
        ("chr", "character device (not opened)", "Size: not shown"),
        ("dir", "directory", "Size: not shown"),
        (
            "file.txt",
            "regular file",
            "Size: 10 bytes (metadata only; contents not read)",
        ),
        ("link", "symlink (not followed)", "Size: not shown"),
        ("pipe", "FIFO (not opened)", "Size: not shown"),
        ("sock", "socket (not opened)", "Size: not shown"),
        ("unk", "unknown type (not opened)", "Size: not shown"),
        (
            "zfile",
            "regular file",
            "Size: 5 bytes (metadata only; contents not read)",
        ),
    ];
    for (index, (name, kind, size)) in expected.iter().enumerate() {
        let entry = format!("id:legacy-preview-entry-{index}");
        assert!(app.screen().matches(&entry)?, "missing {entry}");
        assert_eq!(
            view_text(&app, &format!("id:legacy-preview-entry-name-{index}")),
            *name
        );
        assert_eq!(
            view_text(&app, &format!("id:legacy-preview-entry-type-{index}")),
            *kind
        );
        assert_eq!(
            view_text(&app, &format!("id:legacy-preview-entry-size-{index}")),
            *size
        );
    }
    assert!(!app.screen().matches("id:legacy-preview-entry-9")?);
    Ok(())
}

#[test]
fn empty_directory_shows_zero_count_zero_types_zero_size_and_empty_note() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        Vec::new(),
        None,
    )))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 0")?;
    assert_eq!(
        view_text(&app, PREVIEW_TYPES),
        "Listed types: directories 0, regular files 0, symlinks 0, FIFOs 0, sockets 0, block devices 0, character devices 0, unknown 0"
    );
    assert_eq!(
        view_text(&app, PREVIEW_SIZE),
        "Listed regular-file sizes (metadata only; contents not read): 0 bytes"
    );
    assert_eq!(view_text(&app, PREVIEW_EMPTY), EMPTY_TEXT);
    assert!(!app.screen().matches(PREVIEW_SYMLINK_NOTE)?);
    assert!(!app.screen().matches(PREVIEW_SPECIAL_NOTE)?);
    assert!(!app.screen().matches(PREVIEW_TRUNCATED)?);
    assert!(app.screen().matches(PREVIEW_ENTRIES)?);
    assert!(!app.screen().matches("id:legacy-preview-entry-0")?);
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    assert!(app.screen().matches(PREVIEW_CANCEL)?);
    assert!(app.screen().matches(PREVIEW_CLOSE)?);
    assert_eq!(port.calls(), 1);
    Ok(())
}

#[test]
fn truncated_and_overflow_results_use_exact_sentences() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        vec![regular(b"a", 7)],
        Some(nekooffice_migration::RootInventoryTruncation::EntryNameTooLong),
    )))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(
        &mut app,
        PREVIEW_COUNT,
        "Top-level entries listed: 1 (truncated; more entries may exist)",
    )?;
    assert_eq!(
        view_text(&app, PREVIEW_SIZE),
        "Listed regular-file sizes (metadata only; contents not read; partial): 7 bytes"
    );
    assert_eq!(view_text(&app, PREVIEW_TRUNCATED), TRUNCATED_TEXT);
    assert!(!app.screen().matches(PREVIEW_EMPTY)?);
    assert!(app.screen().matches(PREVIEW_RETRY)?);

    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        vec![regular(b"a", u64::MAX), regular(b"b", 1)],
        None,
    )))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_SIZE, SIZE_OVERFLOW_TEXT)?;
    assert_eq!(
        view_text(&app, PREVIEW_COUNT),
        "Top-level entries listed: 2"
    );
    assert_eq!(
        view_text(&app, "id:legacy-preview-entry-size-0"),
        format!(
            "Size: {} bytes (metadata only; contents not read)",
            u64::MAX
        ),
        "overflowed total keeps per-entry metadata sizes"
    );
    assert_eq!(
        view_text(&app, "id:legacy-preview-entry-size-1"),
        "Size: 1 bytes (metadata only; contents not read)"
    );
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    Ok(())
}

#[test]
fn symlink_and_special_notes_appear_only_when_their_counts_are_nonzero() -> Result<(), String> {
    let cases: [(
        &str,
        Vec<nekooffice_migration::RootInventoryEntry>,
        bool,
        bool,
    ); 3] = [
        ("plain", vec![directory(b"d")], false, false),
        (
            "symlink",
            vec![special(b"s", RootInventoryEntryKind::Symlink)],
            true,
            false,
        ),
        (
            "special",
            vec![special(b"p", RootInventoryEntryKind::Fifo)],
            false,
            true,
        ),
    ];
    for (name, entries, show_symlink, show_special) in cases {
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            entries, None,
        )))]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_legacy_check(&mut app)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_until(
            &mut app,
            |app| app.screen().matches(PREVIEW_ENTRIES).unwrap_or(false),
            &format!("{name} entries"),
        )?;
        assert_eq!(
            app.screen().matches(PREVIEW_SYMLINK_NOTE)?,
            show_symlink,
            "{name}: symlink note"
        );
        assert_eq!(
            app.screen().matches(PREVIEW_SPECIAL_NOTE)?,
            show_special,
            "{name}: special note"
        );
        assert!(!app.screen().matches(PREVIEW_EMPTY)?);
        assert!(!app.screen().matches(PREVIEW_TRUNCATED)?);
    }
    Ok(())
}

#[test]
fn entry_names_use_bounded_escaped_display_in_raw_byte_order() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        vec![directory(b"nl\n"), directory(b"bad-\xFF")],
        None,
    )))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 2")?;
    assert_eq!(
        view_text(&app, "id:legacy-preview-entry-name-0"),
        "bad-\\xFF"
    );
    assert_eq!(view_text(&app, "id:legacy-preview-entry-name-1"), "nl\\x0A");
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains('\u{FFFD}'))
    );
    Ok(())
}

#[test]
fn root_display_uses_shared_escaper_while_request_keeps_raw_bytes() -> Result<(), String> {
    let base = b"/tmp/nko-\xFF-\n";
    let plan = plan_with_base(base);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        Vec::new(),
        None,
    )))]);
    let mut app = start_headless(props_with_port(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let mut raw = base.to_vec();
    raw.extend_from_slice(b"/dev.nekowite.app");
    assert_eq!(port.request_roots(), vec![raw]);
    assert_eq!(
        view_text(&app, PREVIEW_ROOT),
        "/tmp/nko-\\xFF-\\x0A/dev.nekowite.app"
    );
    wait_absent(&mut app, PREVIEW_ERROR)?;
    Ok(())
}
