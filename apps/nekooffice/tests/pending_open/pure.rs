//! NKO-129 pure pending-open behavior: CLI parsing, request IDs, FIFO state,
//! stale cancel action replay and bounded path display.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::pending_open::{
    EnqueueError, MAX_DISPLAY_PATH_CHARS, MAX_REJECTION_HINTS, PendingCancelAction,
    PendingOpenIntent, PendingOpenRejectionKind, PendingOpenSnapshot, PendingOpenState,
    bounded_display_path,
};
use nekooffice_migration::RootProbe;

use super::{AbsentProbe, parse, parse_os, path_bytes, valid_plan};

#[test]
fn parse_no_args_is_empty() {
    let snapshot = parse(&[], None);
    assert!(snapshot.intents().is_empty());
    assert!(snapshot.rejections().is_empty());
    assert_eq!(snapshot.rejected_total(), 0);
    assert!(!snapshot.has_content());
}

#[test]
fn parse_assigns_stable_nonzero_ids_and_preserves_raw_paths() {
    let snapshot = parse(
        &[
            "/tmp/a/./b/../笔记.md",
            "/tmp/a/./b/../笔记.md",
            "/tmp//double//slash/./x.md",
        ],
        None,
    );
    assert_eq!(snapshot.rejected_total(), 0);
    assert!(snapshot.rejections().is_empty());
    let intents = snapshot.intents();
    assert_eq!(intents.len(), 3, "same path stays two intents");
    let ids: Vec<u64> = intents.iter().map(PendingOpenIntent::request_id).collect();
    assert_eq!(ids, vec![1, 2, 3], "ids are non-zero and not renumbered");
    assert_eq!(
        path_bytes(intents[0].path()),
        "/tmp/a/./b/../笔记.md".as_bytes()
    );
    assert_eq!(intents[0].path(), intents[1].path());
    assert_eq!(path_bytes(intents[1].path()), path_bytes(intents[0].path()));
    assert_eq!(
        path_bytes(intents[2].path()),
        b"/tmp//double//slash/./x.md",
        "`.` and repeated slash bytes are preserved"
    );
    assert!(snapshot.has_content());

    let raw = OsString::from_vec(vec![b'/', b't', b'm', b'p', b'/', 0xFF, b'.', b'm', b'd']);
    let raw_snapshot = parse_os(std::slice::from_ref(&raw), None);
    assert_eq!(raw_snapshot.intents().len(), 1);
    assert_eq!(
        path_bytes(raw_snapshot.intents()[0].path()),
        raw.as_bytes(),
        "non-UTF-8 path bytes are preserved"
    );
    assert_eq!(raw_snapshot.intents()[0].request_id(), 1);
}

#[test]
fn parse_joins_relative_only_with_absolute_cwd() {
    let joined = parse(&["notes/a.md", "./b/../c.md"], Some("/home/user"));
    assert_eq!(joined.rejected_total(), 0);
    assert_eq!(joined.intents().len(), 2);
    assert_eq!(
        path_bytes(joined.intents()[0].path()),
        b"/home/user/notes/a.md"
    );
    assert_eq!(
        path_bytes(joined.intents()[1].path()),
        b"/home/user/./b/../c.md",
        "`.` and `..` bytes are preserved"
    );

    let trailing = parse(&["a.md"], Some("/home/user/"));
    assert_eq!(path_bytes(trailing.intents()[0].path()), b"/home/user/a.md");

    let without_cwd = parse(&["relative.md"], None);
    assert!(without_cwd.intents().is_empty(), "no cwd: batch empty");
    assert_eq!(without_cwd.rejected_total(), 1);
    assert_eq!(
        without_cwd.rejections()[0].kind(),
        PendingOpenRejectionKind::RelativeWithoutAbsoluteCwd
    );
    let absolute_only = parse(&["/abs/path.md"], None);
    assert_eq!(absolute_only.rejected_total(), 0);
    assert_eq!(absolute_only.intents().len(), 1);
    assert_eq!(
        path_bytes(absolute_only.intents()[0].path()),
        b"/abs/path.md"
    );

    let relative_cwd = parse(&["relative.md"], Some("relative/dir"));
    assert!(relative_cwd.intents().is_empty());
    assert_eq!(
        relative_cwd.rejections()[0].kind(),
        PendingOpenRejectionKind::RelativeWithoutAbsoluteCwd
    );
    let absolute_with_relative_cwd = parse(&["/abs/path.md"], Some("relative/dir"));
    assert_eq!(absolute_with_relative_cwd.intents().len(), 1);
    assert_eq!(absolute_with_relative_cwd.rejected_total(), 0);
    assert_eq!(
        path_bytes(absolute_with_relative_cwd.intents()[0].path()),
        b"/abs/path.md"
    );
}

#[test]
fn parse_handles_options_and_double_dash_operands() {
    let new_window = parse(&["--new-window", "/tmp/a.md"], None);
    assert!(
        new_window.intents().is_empty(),
        "error batch is all-or-nothing"
    );
    assert_eq!(new_window.rejected_total(), 1);
    assert_eq!(
        new_window.rejections()[0].kind(),
        PendingOpenRejectionKind::UnsupportedNewWindow
    );
    assert_eq!(new_window.rejections()[0].position(), 1);

    let options = parse(&["-h", "--bogus", "/tmp/a.md"], None);
    assert!(options.intents().is_empty());
    assert_eq!(options.rejected_total(), 2);
    let kinds: Vec<PendingOpenRejectionKind> =
        options.rejections().iter().map(|r| r.kind()).collect();
    assert_eq!(
        kinds,
        vec![
            PendingOpenRejectionKind::UnsupportedOption,
            PendingOpenRejectionKind::UnsupportedOption
        ]
    );

    let after_separator = parse(&["--", "--new-window"], Some("/home/user"));
    assert_eq!(after_separator.rejected_total(), 0);
    assert_eq!(after_separator.intents().len(), 1);
    assert_eq!(
        path_bytes(after_separator.intents()[0].path()),
        b"/home/user/--new-window"
    );

    let mixed = parse(
        &["/tmp/a.md", "--", "--new-window", "-x"],
        Some("/home/user"),
    );
    assert_eq!(mixed.rejected_total(), 0);
    let paths: Vec<&[u8]> = mixed
        .intents()
        .iter()
        .map(|intent| path_bytes(intent.path()))
        .collect();
    assert_eq!(
        paths,
        vec![
            b"/tmp/a.md".as_slice(),
            b"/home/user/--new-window".as_slice(),
            b"/home/user/-x".as_slice()
        ]
    );
}

#[test]
fn parse_rejects_uri_schemes_but_allows_colon_paths() {
    let rejected = parse(
        &[
            "file:///tmp/a",
            "file:x",
            "https://example/x",
            "notes:1",
            "MAILTO:a",
        ],
        Some("/home/user"),
    );
    assert!(rejected.intents().is_empty());
    assert_eq!(rejected.rejected_total(), 5);
    assert_eq!(rejected.rejections().len(), MAX_REJECTION_HINTS);
    for rejection in rejected.rejections() {
        assert_eq!(rejection.kind(), PendingOpenRejectionKind::UriScheme);
    }

    let allowed = parse(
        &["/tmp/a:b.md", "dir/a:b.md", "./a:b.md"],
        Some("/home/user"),
    );
    assert_eq!(allowed.rejected_total(), 0);
    let paths: Vec<&[u8]> = allowed
        .intents()
        .iter()
        .map(|intent| path_bytes(intent.path()))
        .collect();
    assert_eq!(
        paths,
        vec![
            b"/tmp/a:b.md".as_slice(),
            b"/home/user/dir/a:b.md".as_slice(),
            b"/home/user/./a:b.md".as_slice()
        ]
    );
}

#[test]
fn parse_rejects_empty_and_nul_and_enqueues_nothing() {
    let nul = OsString::from_vec(b"/tmp/a\0b".to_vec());
    let args = vec![OsString::from("/tmp/ok.md"), OsString::from(""), nul];
    let snapshot = parse_os(&args, None);
    assert!(snapshot.intents().is_empty(), "any error empties the batch");
    assert_eq!(snapshot.rejected_total(), 2);
    assert_eq!(snapshot.rejections().len(), 2);
    assert_eq!(
        snapshot.rejections()[0].kind(),
        PendingOpenRejectionKind::EmptyArgument
    );
    assert_eq!(snapshot.rejections()[0].position(), 2);
    assert_eq!(
        snapshot.rejections()[1].kind(),
        PendingOpenRejectionKind::NulByte
    );
    assert_eq!(snapshot.rejections()[1].position(), 3);
}

#[test]
fn parse_real_window_fixture_keeps_ids_and_bounded_tails() {
    let cwd = format!("/{}/", "非常长的绝对工作目录-".repeat(12));
    let mut missing = b"missing-".to_vec();
    missing.push(0xFF);
    missing.extend_from_slice(b".mdx");
    let args = vec![
        OsString::from("草稿.md"),
        OsString::from("草稿.md"),
        OsString::from_vec(missing),
    ];
    let snapshot = parse_os(&args, Some(&cwd));
    assert_eq!(snapshot.rejected_total(), 0);
    assert_eq!(snapshot.intents().len(), 3);
    let ids: Vec<u64> = snapshot
        .intents()
        .iter()
        .map(PendingOpenIntent::request_id)
        .collect();
    assert_eq!(ids, vec![1, 2, 3], "same filename twice stays two intents");
    assert_eq!(
        path_bytes(snapshot.intents()[0].path()),
        path_bytes(snapshot.intents()[1].path())
    );
    assert!(path_bytes(snapshot.intents()[0].path()).ends_with("/草稿.md".as_bytes()));
    assert!(path_bytes(snapshot.intents()[2].path()).ends_with(b"/missing-\xff.mdx"));

    let first = bounded_display_path(snapshot.intents()[0].path(), MAX_DISPLAY_PATH_CHARS);
    assert!(first.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(first.starts_with('…'), "{first}");
    assert!(first.ends_with("草稿.md"), "{first}");
    let missing_display =
        bounded_display_path(snapshot.intents()[2].path(), MAX_DISPLAY_PATH_CHARS);
    assert!(missing_display.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(missing_display.starts_with('…'), "{missing_display}");
    assert!(
        missing_display.ends_with("missing-\\xFF.mdx"),
        "{missing_display}"
    );
}

#[test]
fn parse_bounds_rejection_hints_and_reports_total() {
    let snapshot = parse(&["-a", "-b", "-c", "-d", "-e"], None);
    assert!(snapshot.intents().is_empty());
    assert_eq!(snapshot.rejected_total(), 5);
    assert_eq!(snapshot.rejections().len(), MAX_REJECTION_HINTS);
    let positions: Vec<usize> = snapshot.rejections().iter().map(|r| r.position()).collect();
    assert_eq!(positions, vec![1, 2, 3]);
}

#[test]
fn parse_keeps_new_window_rejection_ahead_of_unknown_options() {
    let snapshot = parse(&["-a", "-b", "-c", "--new-window"], None);
    assert!(snapshot.intents().is_empty());
    assert_eq!(snapshot.rejected_total(), 4);
    assert_eq!(snapshot.rejections().len(), MAX_REJECTION_HINTS);
    assert!(
        snapshot.rejections().iter().any(|rejection| {
            rejection.kind() == PendingOpenRejectionKind::UnsupportedNewWindow
                && rejection.position() == 4
        }),
        "explicit --new-window hint survives the hint bound: {:?}",
        snapshot.rejections()
    );
}

#[test]
fn bounded_display_path_keeps_tail_of_dense_invalid_continuation_bytes() {
    let mut raw = b"/a/".to_vec();
    raw.extend(std::iter::repeat_n(0x80u8, 600));
    let raw = OsString::from_vec(raw);
    let display = bounded_display_path(Path::new(&raw), MAX_DISPLAY_PATH_CHARS);
    assert!(display.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(display.starts_with('…'), "{display}");
    assert!(
        display.matches("\\x80").count() >= 1,
        "non-UTF-8 tail escapes are kept: {display}"
    );
    assert!(
        display.ends_with("\\x80"),
        "non-UTF-8 tail escapes are kept: {display}"
    );
}

#[test]
fn bounded_display_path_accepts_unlimited_max_chars() {
    assert_eq!(
        bounded_display_path(Path::new("/tmp/笔记.md"), usize::MAX),
        "/tmp/笔记.md"
    );
    let raw = OsString::from_vec(b"/a/\x80".to_vec());
    assert_eq!(
        bounded_display_path(Path::new(&raw), usize::MAX),
        "/a/\\x80"
    );
}

#[test]
fn bounded_display_path_handles_huge_valid_prefixes() {
    let ascii = format!("/{}", "a".repeat(8 * 1024 * 1024));
    let ascii_display = bounded_display_path(Path::new(&ascii), MAX_DISPLAY_PATH_CHARS);
    assert_eq!(ascii_display.chars().count(), MAX_DISPLAY_PATH_CHARS);
    assert!(ascii_display.starts_with('…'));

    let cjk = format!("/{}", "文".repeat(1024 * 1024));
    let cjk_display = bounded_display_path(Path::new(&cjk), MAX_DISPLAY_PATH_CHARS);
    assert!(cjk_display.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(cjk_display.starts_with('…'));
    assert!(cjk_display.ends_with('文'));
}

#[test]
fn bounded_display_path_escapes_controls_bidi_non_utf8_and_backslashes() {
    let cjk = bounded_display_path(Path::new("/tmp/笔记:草稿.md"), MAX_DISPLAY_PATH_CHARS);
    assert_eq!(
        cjk, "/tmp/笔记:草稿.md",
        "CJK and plain colons stay readable"
    );

    let escaped = bounded_display_path(
        Path::new("/tmp/\u{202e}evil\nname\\tail"),
        MAX_DISPLAY_PATH_CHARS,
    );
    assert!(!escaped.contains('\u{202e}'), "raw bidi control is escaped");
    assert!(!escaped.contains('\n'), "raw control is escaped");
    assert!(escaped.contains("\\u{202E}"), "{escaped}");
    assert!(escaped.contains("\\n"), "{escaped}");
    assert!(escaped.contains("\\\\"), "backslash is escaped: {escaped}");

    let raw = OsString::from_vec(vec![b'/', b't', b'm', b'p', b'/', 0xFF]);
    let raw_display = bounded_display_path(Path::new(&raw), MAX_DISPLAY_PATH_CHARS);
    assert!(raw_display.contains("\\xFF"), "{raw_display}");

    let exact: String = format!("/{}", "a".repeat(MAX_DISPLAY_PATH_CHARS - 1));
    let exact_display = bounded_display_path(Path::new(&exact), MAX_DISPLAY_PATH_CHARS);
    assert_eq!(exact_display, exact);
    assert_eq!(exact_display.chars().count(), MAX_DISPLAY_PATH_CHARS);
    assert!(!exact_display.contains('…'));

    let long = format!("/{}/草稿.md", "very-long-directory-segment-".repeat(8));
    let bounded = bounded_display_path(Path::new(&long), MAX_DISPLAY_PATH_CHARS);
    assert!(bounded.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(bounded.starts_with('…'), "marker is in front: {bounded}");
    assert!(
        bounded.ends_with("草稿.md"),
        "tail keeps filename and extension: {bounded}"
    );

    let escapes = format!("/{}/草稿.md", "\u{202E}".repeat(40));
    let bounded_escapes = bounded_display_path(Path::new(&escapes), MAX_DISPLAY_PATH_CHARS);
    assert!(bounded_escapes.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(bounded_escapes.starts_with('…'));
    assert!(bounded_escapes.ends_with("草稿.md"), "{bounded_escapes}");
    assert!(!bounded_escapes.contains('\u{202E}'));
    assert!(bounded_escapes.contains("\\u{202E}"));
    assert_eq!(
        bounded_escapes
            .replace("\\u{202E}", "")
            .replace("/草稿.md", ""),
        "…",
        "cut points keep whole escape tokens: {bounded_escapes}"
    );

    let mut raw_long = vec![b'/'];
    raw_long.extend(std::iter::repeat_n(b'a', 200));
    raw_long.extend_from_slice(b"/missing-");
    raw_long.push(0xFF);
    raw_long.extend_from_slice(b".mdx");
    let raw_long = OsString::from_vec(raw_long);
    let bounded_raw = bounded_display_path(Path::new(&raw_long), MAX_DISPLAY_PATH_CHARS);
    assert!(bounded_raw.chars().count() <= MAX_DISPLAY_PATH_CHARS);
    assert!(bounded_raw.starts_with('…'));
    assert!(
        bounded_raw.ends_with("missing-\\xFF.mdx"),
        "non-UTF-8 filename tail keeps extension: {bounded_raw}"
    );
}

#[test]
fn state_rejects_zero_and_duplicate_ids_even_after_cancel_without_renumbering() {
    let mut state = PendingOpenState::empty();
    assert_eq!(
        state.enqueue(PendingOpenIntent::new(0, "/zero")),
        Err(EnqueueError::ZeroRequestId)
    );
    assert_eq!(state.count(), 0);
    assert_eq!(state.enqueue(PendingOpenIntent::new(1, "/same.md")), Ok(()));
    assert_eq!(
        state.enqueue(PendingOpenIntent::new(1, "/same.md")),
        Err(EnqueueError::DuplicateRequestId)
    );
    assert_eq!(state.enqueue(PendingOpenIntent::new(2, "/same.md")), Ok(()));
    assert_eq!(
        state.count(),
        2,
        "same path with distinct IDs stays two intents"
    );
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(1));

    assert!(state.cancel(1));
    assert_eq!(state.count(), 1);
    assert_eq!(
        state.first().map(PendingOpenIntent::request_id),
        Some(2),
        "remaining request keeps its original ID"
    );

    assert!(!state.cancel(1), "replaying the stale cancel is a no-op");
    assert_eq!(state.count(), 1);
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(2));
    assert_eq!(
        state.enqueue(PendingOpenIntent::new(1, "/other.md")),
        Err(EnqueueError::DuplicateRequestId),
        "cancelled ID stays reserved"
    );
    assert_eq!(state.count(), 1);
    assert!(!state.cancel(99));
    assert_eq!(state.count(), 1);

    assert!(state.cancel(2));
    assert_eq!(state.count(), 0);
    assert!(state.first().is_none());
    assert!(!state.cancel(2));
}

#[test]
fn state_from_snapshot_preserves_ids_and_bounded_rejections() {
    let snapshot = parse(&["/tmp/one.md", "/tmp/two.md"], None);
    let mut state = PendingOpenState::from_snapshot(snapshot);
    assert_eq!(state.count(), 2);
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(1));
    assert!(state.cancel(1));
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(2));
    assert_eq!(
        state.enqueue(PendingOpenIntent::new(1, "/tmp/replay.md")),
        Err(EnqueueError::DuplicateRequestId)
    );

    let rejected = parse(&["-a", "-b", "-c", "-d"], None);
    let state = PendingOpenState::from_snapshot(rejected);
    assert_eq!(state.count(), 0);
    assert_eq!(state.rejected_total(), 4);
    assert_eq!(state.rejections().len(), MAX_REJECTION_HINTS);
    assert!(state.has_content());
}

// NSH Headless 0.10.1 resolves presses through the live selector tree
// (`Screen::press_target` / `pressable`) and exposes no public way to dispatch
// an event to a disposed or stale NodeId. Old-handler replay is therefore
// proved at the pending action type boundary used by `pending_view`; a
// press-only UI test cannot distinguish captured-ID cancel from
// cancel-current-first.
#[test]
fn stale_rendered_cancel_action_replay_never_removes_the_next_intent() {
    let snapshot = parse(&["/tmp/one.md", "/tmp/two.md"], None);
    let mut state = PendingOpenState::from_snapshot(snapshot);
    let first_action = PendingCancelAction::for_first(&state).expect("rendered first action");
    assert_eq!(first_action.request_id(), 1);
    assert!(first_action.apply(&mut state));
    assert_eq!(state.count(), 1);
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(2));

    // Distinguishing check: an implementation that cancels the current
    // first item at replay time would delete request 2 here.
    assert!(!first_action.apply(&mut state), "stale action is a no-op");
    assert_eq!(state.count(), 1, "stale action keeps the next intent");
    assert_eq!(state.first().map(PendingOpenIntent::request_id), Some(2));

    let second_action = PendingCancelAction::for_first(&state).expect("rendered next action");
    assert_eq!(second_action.request_id(), 2);
    assert!(second_action.apply(&mut state));
    assert_eq!(state.count(), 0);
    assert!(!second_action.apply(&mut state));
}

#[test]
fn app_props_snapshot_participates_in_value_equality() {
    let plan = valid_plan();
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let first = parse(&["/tmp/one.md"], None);
    let second = parse(&["/tmp/two.md"], None);
    let with_first = AppProps::with_pending_open(plan.clone(), Arc::clone(&probe), first.clone());
    let same_first = AppProps::with_pending_open(plan.clone(), Arc::clone(&probe), first);
    let with_second = AppProps::with_pending_open(plan.clone(), Arc::clone(&probe), second);
    let default_new = AppProps::new(plan.clone(), Arc::clone(&probe));
    let empty_with = AppProps::with_pending_open(
        plan.clone(),
        Arc::clone(&probe),
        PendingOpenSnapshot::empty(),
    );
    assert!(with_first == same_first);
    assert!(with_first != with_second);
    assert!(default_new == empty_with);
}
