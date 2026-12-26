//! TeX project member save, byte preservation, copy and reopen integration tests.

use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::symlink;
use std::sync::Mutex;

use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectEntryName, TexProjectFileSignature, TexProjectMainOutcome,
    TexProjectMainRequest, TexProjectNode, TexProjectPort, TexProjectRelativePath,
    TexProjectRootPath, TexProjectSnapshot, TexProjectSnapshotOutcome, TexProjectSnapshotRequest,
    TexProjectTree, TexProjectTruncation,
};
use nekooffice_platform::{CancelFlag, LinuxTexProjectPort};

use super::*;

const CLEAN_SAVED: &str = "No unsaved changes (saved to file).";
const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";
const SAVED_OVERWRITE: &str = "Saved to the file.";
const BOUND_REASON: &str = "No unsaved changes.";
const COPY_SAVED: &str = "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.";
const MEMBER_ROW: &str = "id:tex-project-panel-row-3";
const MAIN_ROW: &str = "id:tex-project-panel-row-4";
const DIR_ROW: &str = "id:tex-project-panel-row-2";
const NON_TEX_ROW: &str = "id:tex-project-panel-row-1";
const REFS_ROW: &str = "id:tex-project-panel-row-6";

fn is_button(app: &Headless, selector: &str) -> Result<bool, String> {
    let node = app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing accessibility node {selector}"))?;
    Ok(node.role == Some(nsh_core::AccessibilityRole::Button))
}
const MEMBER_PERMISSION: &str = "The file could not be read: permission denied; no tab was added.";
const MEMBER_MISSING: &str = "The project folder or file is no longer present; no tab was added.";
const MEMBER_UNSAFE: &str =
    "The file is not a safe regular file inside the project; no tab was added.";
const MEMBER_CHANGED: &str =
    "The project or file changed while it was being opened; no tab was added. Try again.";
const TEX_TOO_LARGE: &str =
    "The selected file exceeds the memory-only open limit; no tab was opened.";
const TEX_INVALID_TEXT: &str =
    "The selected file is not plain UTF-8 text without NUL characters; no tab was opened.";

fn editor_text(app: &Headless) -> Result<String, String> {
    Ok(app
        .screen()
        .input_field_text("id:tex-editor")?
        .unwrap_or_default()
        .to_owned())
}

fn open_member(app: &mut Headless, selector: &str, tab: &str) -> Result<(), String> {
    app.press(selector)?;
    app.wait_for(tab)?;
    wait_text(app, "id:tex-dirty-status", CLEAN_SAVED)?;
    Ok(())
}

fn assert_member_tab(app: &Headless, tab: &str, title: &str) -> Result<(), String> {
    assert_eq!(text(app, tab), title);
    assert!(!present(app, "id:tex-source-badge")?);
    assert_eq!(text(app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(app, "id:tex-save-reason"), BOUND_REASON);
    assert!(present(app, "id:tex-project-panel")?);
    Ok(())
}

#[test]
fn member_row_activation_opens_bound_tab_and_saves_only_member() -> Result<(), String> {
    let fixture = project("member-open", "main.tex", b"main body");
    let member = fixture.path("chapters/ch1.tex");
    let original_member = fs::read(&member).unwrap();
    assert_replace_fixture(&fixture.path("chapters"), &member)?;
    let original_main = fs::read(fixture.path("main.tex")).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    assert_eq!(text(&app, MEMBER_ROW), "ch1.tex");
    assert!(is_button(&app, MEMBER_ROW)?);
    let row_node = app
        .screen()
        .accessibility(Some(MEMBER_ROW))?
        .ok_or("member row accessibility node")?;
    assert_eq!(row_node.name, "ch1.tex");
    assert_eq!(row_node.label.as_deref(), Some("ch1.tex"));
    assert!(is_button(&app, MAIN_ROW)?);
    assert!(!is_button(&app, DIR_ROW)?);
    assert!(!is_button(&app, NON_TEX_ROW)?);
    assert!(!is_button(&app, REFS_ROW)?);

    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert_member_tab(&app, "id:note-tab-2", "#2 ch1.tex")?;
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    assert_eq!(fs::read(&member).unwrap(), original_member);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), original_main);

    paste_tex(&mut app, "X")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex •");
    assert!(app.screen().enabled("id:tex-save")?);
    let requests_before = app.screen().file_requests().len();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    let mut expected = original_member.clone();
    expected.extend_from_slice(b"X");
    assert_eq!(fs::read(&member).unwrap(), expected);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), original_main);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);

    paste_tex(&mut app, "Y")?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    expected.extend_from_slice(b"Y");
    assert_eq!(fs::read(&member).unwrap(), expected);
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), original_main);
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex");
    Ok(())
}

#[test]
fn member_save_preserves_bom_crlf_cr_mixed_missing_newline_and_unknown() -> Result<(), String> {
    let cases: &[(&str, &[u8])] = &[
        (
            "bom-crlf",
            b"\xEF\xBB\xBF\\unknowncommand{\xE6\x96\x87}\r\n\\input{x}\r\n",
        ),
        ("cr", b"\\section{A}\rline\r"),
        ("mixed", b"A\r\nB\nC\rD"),
        ("missing-final-newline", b"\\end{document}"),
        (
            "unknown-commands",
            b"\\unknowncmd{\\other{x}}\n\\begin{weird}\n",
        ),
    ];
    for (label, raw) in cases {
        let fixture = project(&format!("member-bytes-{label}"), "main.tex", b"main");
        let member = fixture.path("chapters/ch1.tex");
        fixture.write("chapters/ch1.tex", raw);
        assert_replace_fixture(&fixture.path("chapters"), &member)?;
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_project(&mut app, &fixture)?;
        open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
        paste_tex(&mut app, "Z")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
        let mut expected = raw.to_vec();
        expected.push(b'Z');
        assert_eq!(fs::read(&member).unwrap(), expected, "{label}");
        assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
        assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED, "{label}");
    }
    Ok(())
}

#[test]
fn save_copy_keeps_member_binding_and_member_save_still_overwrites() -> Result<(), String> {
    let fixture = project("member-copy", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    let copy = fixture.path("copy.tex");
    let original_member = fs::read(&member).unwrap();
    assert_replace_fixture(&fixture.path("chapters"), &member)?;
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    paste_tex(&mut app, "A")?;
    app.on_pick_save_path(Some(copy.clone()))?;
    app.press("id:tex-save-copy")?;
    wait_text(&mut app, "id:tex-save-copy-status", COPY_SAVED)?;
    let mut expected = original_member.clone();
    expected.extend_from_slice(b"A");
    assert_eq!(fs::read(&copy).unwrap(), expected);
    assert_eq!(fs::read(&member).unwrap(), original_member);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(app.screen().enabled("id:tex-save")?);

    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&member).unwrap(), expected);
    assert_eq!(fs::read(&copy).unwrap(), expected);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    Ok(())
}

#[test]
fn member_saved_then_closed_reopens_with_fresh_snapshot_and_saves_again() -> Result<(), String> {
    let fixture = project("member-reopen", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    assert_replace_fixture(&fixture.path("chapters"), &member)?;
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    paste_tex(&mut app, "A")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&member).unwrap(), b"\\section{One}\nA");
    app.press("id:note-tab-close-2")?;
    app.wait_for_gone("id:note-tab-2", std::time::Duration::from_secs(2))?;
    open_member(&mut app, MEMBER_ROW, "id:note-tab-3")?;
    assert_eq!(editor_text(&app)?, "\\section{One}\nA");
    paste_tex(&mut app, "B")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&member).unwrap(), b"\\section{One}\nAB");
    Ok(())
}

#[test]
fn external_rewrite_opens_fresh_content_and_permission_maps() -> Result<(), String> {
    let fixture = project("member-external", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    fixture.write("chapters/ch1.tex", b"external");
    assert_replace_fixture(&fixture.path("chapters"), &member)?;
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    fixture.write("chapters/ch1.tex", b"new external");
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert_eq!(editor_text(&app)?, "new external");
    paste_tex(&mut app, "Z")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&member).unwrap(), b"new externalZ");

    if effective_uid() != 0 {
        let fixture = project("member-permission", "main.tex", b"main");
        let member = fixture.path("chapters/ch1.tex");
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_project(&mut app, &fixture)?;
        fs::set_permissions(&member, fs::Permissions::from_mode(0o000)).unwrap();
        app.press(MEMBER_ROW)?;
        wait_text(&mut app, "id:tex-project-member-error", MEMBER_PERMISSION)?;
        assert!(!present(&app, "id:note-tab-2")?);
        fs::set_permissions(&member, fs::Permissions::from_mode(0o644)).unwrap();
    }
    Ok(())
}

#[test]
fn member_row_failures_delete_symlink_root_swap_invalid_and_too_large() -> Result<(), String> {
    // Deleted member -> Missing.
    let fixture = project("member-missing", "main.tex", b"main");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    fs::remove_file(fixture.path("chapters/ch1.tex")).unwrap();
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_MISSING)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(editor_text(&app)?, "main");

    // Replaced with a symlink -> Unsafe.
    let fixture = project("member-symlink", "main.tex", b"main");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    fs::remove_file(fixture.path("chapters/ch1.tex")).unwrap();
    symlink(fixture.path("main.tex"), fixture.path("chapters/ch1.tex")).unwrap();
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_UNSAFE)?;
    assert!(!present(&app, "id:note-tab-2")?);

    // Root directory swapped -> Changed.
    let fixture = project("member-root-swap", "main.tex", b"main");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    let old = fixture.root.with_extension("old-root");
    fs::rename(&fixture.root, &old).unwrap();
    fs::create_dir(&fixture.root).unwrap();
    fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o700)).unwrap();
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\noutput = \"main.pdf\"\n",
    );
    fixture.write("main.tex", b"main");
    fixture.write("chapters/ch1.tex", b"\\section{One}\n");
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_CHANGED)?;
    assert!(!present(&app, "id:note-tab-2")?);
    fs::remove_dir_all(&old).unwrap();

    // Invalid UTF-8 bytes -> existing TexOpenInvalidText copy.
    let fixture = project("member-invalid", "main.tex", b"main");
    fixture.write("chapters/ch1.tex", &[0xff, 0xfe, 0x00]);
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", TEX_INVALID_TEXT)?;
    assert!(!present(&app, "id:note-tab-2")?);

    // Sparse file over the bounded limit -> existing TexOpenTooLarge copy.
    let fixture = project("member-large", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    let file = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&member)
        .unwrap();
    file.set_len(8_388_609).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", TEX_TOO_LARGE)?;
    assert!(!present(&app, "id:note-tab-2")?);
    Ok(())
}

#[test]
fn uppercase_tex_row_activates_and_non_utf8_member_row_is_static() -> Result<(), String> {
    let fixture = project("member-upper", "main.tex", b"main");
    fixture.write("chapters/Upper.TEX", b"upper");
    let bad_name = std::ffi::OsString::from_vec(b"z\xff.tex".to_vec());
    fixture.write("chapters/placeholder.txt", b"");
    let bad_path = fixture.path("chapters").join(&bad_name);
    fs::write(&bad_path, b"bad").unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    let mut button_rows = Vec::new();
    for index in 0..14 {
        let selector = format!("id:tex-project-panel-row-{index}");
        if present(&app, &selector)? && is_button(&app, &selector)? {
            button_rows.push(text(&app, &selector));
        }
    }
    assert_eq!(button_rows.len(), 3, "{button_rows:?}");
    assert!(button_rows.contains(&"ch1.tex".to_owned()));
    assert!(button_rows.contains(&"Upper.TEX".to_owned()));
    assert!(button_rows.contains(&"main.tex".to_owned()));
    assert!(
        !button_rows
            .iter()
            .any(|name| name.contains("\\x") || name.contains("z"))
    );

    let mut upper_selector = String::new();
    for index in 0..14 {
        let selector = format!("id:tex-project-panel-row-{index}");
        if present(&app, &selector)? && text(&app, &selector) == "Upper.TEX" {
            upper_selector = selector;
        }
    }
    assert!(!upper_selector.is_empty());
    app.press(&upper_selector)?;
    app.wait_for("id:note-tab-2")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 Upper.TEX");
    assert_eq!(editor_text(&app)?, "upper");
    assert_eq!(text(&app, &upper_selector), "Upper.TEX");
    Ok(())
}

#[test]
fn confirm_panel_rows_are_static_and_not_buttons() -> Result<(), String> {
    let fixture = project("member-confirm", "main.tex", b"main");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    assert!(!is_button(&app, "id:tex-project-row-3")?);
    assert!(!is_button(&app, "id:tex-project-row-0")?);
    assert_eq!(text(&app, "id:tex-project-row-3"), "ch1.tex");
    let _ = app.press("id:tex-project-row-3");
    assert!(present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert!(is_button(&app, MEMBER_ROW)?);
    app.press(MEMBER_ROW)?;
    app.wait_for("id:note-tab-2")?;
    Ok(())
}

#[test]
fn outline_and_undo_stay_isolated_between_main_and_member() -> Result<(), String> {
    let fixture = project("member-outline", "main.tex", b"\\section{Main}\n");
    fixture.write("chapters/ch1.tex", b"\\section{One}\n");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    app.press("id:tex-outline-toggle")?;
    app.wait_for("id:tex-outline-item-0")?;
    assert!(text(&app, "id:tex-outline-item-0").contains("Main"));
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert!(!present(&app, "id:tex-outline-panel")?);
    app.press("id:tex-outline-toggle")?;
    app.wait_for("id:tex-outline-item-0")?;
    assert!(text(&app, "id:tex-outline-item-0").contains("One"));
    paste_tex(&mut app, "x")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    app.press("id:tex-undo")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    app.press("id:tex-outline-toggle")?;
    app.press(MAIN_ROW)?;
    app.wait_for("id:tex-editor")?;
    assert!(!present(&app, "id:tex-outline-panel")?);
    app.press("id:tex-outline-toggle")?;
    app.wait_for("id:tex-outline-item-0")?;
    assert!(text(&app, "id:tex-outline-item-0").contains("Main"));
    assert_eq!(editor_text(&app)?, "\\section{Main}\n");
    Ok(())
}

struct TruncatedPort {
    inner: LinuxTexProjectPort,
    snapshot: Mutex<Option<TexProjectSnapshot>>,
}

impl TruncatedPort {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: LinuxTexProjectPort::new(),
            snapshot: Mutex::new(None),
        })
    }

    fn set(&self, snapshot: Option<TexProjectSnapshot>) {
        *self.snapshot.lock().unwrap() = snapshot;
    }
}

impl TexProjectPort for TruncatedPort {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        if let Some(snapshot) = self.snapshot.lock().unwrap().clone() {
            return TexProjectSnapshotOutcome::Snapshot(snapshot);
        }
        self.inner.read_snapshot(request, cancel)
    }

    fn read_main(
        &self,
        request: &TexProjectMainRequest,
        cancel: &CancelFlag,
    ) -> TexProjectMainOutcome {
        self.inner.read_main(request, cancel)
    }
}

fn truncated_snapshot(fixture: &Fixture) -> TexProjectSnapshot {
    let root = TexProjectRootPath::new(fixture.root.as_os_str().to_os_string()).unwrap();
    let request = TexProjectSnapshotRequest::new(root, 1).unwrap();
    let original = match LinuxTexProjectPort::new().read_snapshot(&request, &CancelFlag::new()) {
        TexProjectSnapshotOutcome::Snapshot(snapshot) => snapshot,
        other => panic!("expected real snapshot, got {other:?}"),
    };
    let main_relative = TexProjectRelativePath::new_tex("main.tex").unwrap();
    let main_node = match original.tree().lookup(&main_relative) {
        nekooffice_platform::tex_project::TexProjectLookup::Found(node) => node.clone(),
        other => panic!("main lookup failed: {other:?}"),
    };
    let mut nodes = Vec::with_capacity(512);
    for index in 0..511 {
        let name = format!("a{index:03}.tex");
        nodes.push(
            TexProjectNode::new(
                TexProjectEntryName::new(name).unwrap(),
                TexProjectEntryKind::RegularFile,
                Some(0),
                Some(TexProjectFileSignature::new("s").unwrap()),
                vec![],
            )
            .unwrap(),
        );
    }
    nodes.push(main_node);
    let tree =
        TexProjectTree::new(nodes, Some(TexProjectTruncation::EntryLimit)).expect("truncated tree");
    TexProjectSnapshot::new(original.root_identity(), tree, original.config().clone())
}

#[test]
fn truncated_baseline_rows_are_static_and_clicks_do_nothing() -> Result<(), String> {
    let fixture = project("member-truncated-baseline", "main.tex", b"main");
    let port = TruncatedPort::new();
    port.set(Some(truncated_snapshot(&fixture)));
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    assert!(present(&app, "id:tex-project-panel-truncated")?);
    for selector in [
        "id:tex-project-panel-row-0",
        "id:tex-project-panel-row-1",
        "id:tex-project-panel-row-2",
        "id:tex-project-panel-row-511",
    ] {
        if present(&app, selector)? {
            assert!(!is_button(&app, selector)?, "{selector} must stay static");
        }
    }
    assert_eq!(text(&app, "id:tex-project-panel-row-0"), "a000.tex");
    let _ = app.press("id:tex-project-panel-row-0");
    app.next_change(std::time::Duration::from_millis(30))?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
    Ok(())
}

#[test]
fn fresh_truncated_snapshot_missing_member_reports_changed_in_ui() -> Result<(), String> {
    let fixture = project("member-truncated-fresh", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    let original_member = fs::read(&member).unwrap();
    let port = TruncatedPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    assert!(is_button(&app, MEMBER_ROW)?);
    port.set(Some(truncated_snapshot(&fixture)));
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_CHANGED)?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(editor_text(&app)?, "main");
    assert_eq!(fs::read(&member).unwrap(), original_member);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
    Ok(())
}
