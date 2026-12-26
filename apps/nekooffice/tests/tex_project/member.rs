//! TeX project tree `.tex` member activation integration tests.
//!
//! Real reachable B entries from an active TeX tab: command-templates/home
//! navigation, close-tab buttons (clean and dirty prompt Cancel/Discard),
//! mod+s (lease-gated A entry), save-copy disabled state, and outline open
//! across worker failure/panic. Entries without a TeX-tab UI control
//! (panel, search, palette, rename, trash, new md/mdx/latex, open disk/picker/
//! folder, rename) are probe-only in `tex_project_member_guard.rs`.

use std::os::unix::ffi::OsStringExt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_platform::tex_project::{TexProjectMainRefusal, TexProjectSnapshotRefusal};
use nekooffice_platform::{CancelFlag, LinuxTexProjectPort};

use super::*;

const CLEAN_SAVED: &str = "No unsaved changes (saved to file).";
const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";
const SAVED_OVERWRITE: &str = "Saved to the file.";
const MEMBER_READING: &str = "Opening the project file…";
const MEMBER_STATE_CHANGED: &str =
    "The file was not opened because the window state changed; no tab was added.";
const MEMBER_MISSING: &str = "The project folder or file is no longer present; no tab was added.";
const MEMBER_UNSAFE: &str =
    "The file is not a safe regular file inside the project; no tab was added.";
const MEMBER_PERMISSION: &str = "The file could not be read: permission denied; no tab was added.";
const MEMBER_UNSUPPORTED: &str =
    "This system cannot safely read the project file; no tab was added.";
const MEMBER_CHANGED: &str =
    "The project or file changed while it was being opened; no tab was added. Try again.";
const MEMBER_FAILED: &str = "The project file could not be opened; no tab was added.";
const TEX_TOO_LARGE: &str =
    "The selected file exceeds the memory-only open limit; no tab was opened.";
const WORKER_PANIC: &str = "The file open worker stopped unexpectedly; no tab was added.";
const SAVE_BLOCKED: &str = "Save is unavailable while another operation is in progress.";

const MEMBER_ROW: &str = "id:tex-project-panel-row-3";
const MAIN_ROW: &str = "id:tex-project-panel-row-4";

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

#[derive(Clone)]
enum PortAction {
    Normal,
    RefuseSnapshot(TexProjectSnapshotRefusal),
    RefuseMain(TexProjectMainRefusal),
    PanicSnapshot,
    PanicMain,
    GateSnapshot(Arc<Gate>),
}

struct ScriptedMemberPort {
    inner: LinuxTexProjectPort,
    action: Mutex<PortAction>,
    snapshots: AtomicUsize,
    mains: AtomicUsize,
}

impl ScriptedMemberPort {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: LinuxTexProjectPort::new(),
            action: Mutex::new(PortAction::Normal),
            snapshots: AtomicUsize::new(0),
            mains: AtomicUsize::new(0),
        })
    }

    fn set(&self, action: PortAction) {
        *self.action.lock().unwrap() = action;
    }

    fn snapshots(&self) -> usize {
        self.snapshots.load(Ordering::SeqCst)
    }

    fn mains(&self) -> usize {
        self.mains.load(Ordering::SeqCst)
    }
}

impl TexProjectPort for ScriptedMemberPort {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        let action = self.action.lock().unwrap().clone();
        match action {
            PortAction::RefuseSnapshot(refusal) => {
                return TexProjectSnapshotOutcome::Refused(refusal);
            }
            PortAction::PanicSnapshot => panic!("scripted member snapshot panic"),
            PortAction::GateSnapshot(gate) => gate.enter_and_wait(),
            _ => {}
        }
        self.inner.read_snapshot(request, cancel)
    }

    fn read_main(
        &self,
        request: &TexProjectMainRequest,
        cancel: &CancelFlag,
    ) -> TexProjectMainOutcome {
        self.mains.fetch_add(1, Ordering::SeqCst);
        let action = self.action.lock().unwrap().clone();
        match action {
            PortAction::RefuseMain(refusal) => return TexProjectMainOutcome::Refused(refusal),
            PortAction::PanicMain => panic!("scripted member main panic"),
            _ => {}
        }
        self.inner.read_main(request, cancel)
    }
}

#[test]
fn main_row_selects_existing_main_and_member_row_does_not_duplicate_tabs() -> Result<(), String> {
    let fixture = project("member-dedup", "main.tex", b"main body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    app.press(MAIN_ROW)?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor_text(&app)?, "main body");
    assert!(!present(&app, "id:note-tab-3")?);
    app.press(MEMBER_ROW)?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    assert!(!present(&app, "id:note-tab-3")?);
    app.press(MEMBER_ROW)?;
    assert!(!present(&app, "id:note-tab-3")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex");
    Ok(())
}

#[test]
fn dirty_origin_is_preserved_when_opening_member() -> Result<(), String> {
    let fixture = project("member-dirty-origin", "main.tex", b"main body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "M")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor_text(&app)?, "main bodyM");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    Ok(())
}

#[test]
fn non_utf8_root_member_activates_and_saves() -> Result<(), String> {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let root = base.join(std::ffi::OsString::from_vec(
        format!("nko-member-nonutf8-{}-", std::process::id())
            .into_bytes()
            .into_iter()
            .chain([0xff])
            .collect::<Vec<u8>>(),
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        root.join("nekooffice.toml"),
        b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\noutput = \"main.pdf\"\n",
    )
    .unwrap();
    fs::write(root.join("main.tex"), b"main").unwrap();
    fs::write(root.join("ch1.tex"), b"member").unwrap();
    let fixture = Fixture { root };
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    // Sorted: ch1.tex row 0, main.tex row 1.
    assert_eq!(text(&app, "id:tex-project-panel-row-0"), "ch1.tex");
    open_member(&mut app, "id:tex-project-panel-row-0", "id:note-tab-2")?;
    assert_eq!(editor_text(&app)?, "member");
    paste_tex(&mut app, "!")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(fixture.path("ch1.tex")).unwrap(), b"member!");
    Ok(())
}

#[test]
fn scripted_member_failures_panic_and_recovery_map_exactly() -> Result<(), String> {
    use TexProjectMainRefusal as M;
    use TexProjectSnapshotRefusal as S;
    let fixture = project("member-scripted", "main.tex", b"main body");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    let snapshots_after_open = port.snapshots();
    let snapshot_cases = [
        (S::RootMissing, MEMBER_MISSING),
        (S::UnsafePath, MEMBER_UNSAFE),
        (S::RootNotDirectory, MEMBER_MISSING),
        (S::Unsafe, MEMBER_UNSAFE),
        (S::PermissionDenied, MEMBER_PERMISSION),
        (S::Unsupported, MEMBER_UNSUPPORTED),
        (S::ConfigTooLarge, MEMBER_FAILED),
        (S::Changed, MEMBER_CHANGED),
        (S::Unavailable, MEMBER_FAILED),
        (S::Cancelled, MEMBER_STATE_CHANGED),
    ];
    for (index, (refusal, expected)) in snapshot_cases.into_iter().enumerate() {
        port.set(PortAction::RefuseSnapshot(refusal));
        app.press(MEMBER_ROW)?;
        wait_text(&mut app, "id:tex-project-member-error", expected)?;
        assert!(!present(&app, "id:note-tab-2")?, "{refusal:?}");
        assert_eq!(port.snapshots(), snapshots_after_open + index + 1);
    }
    let main_cases = [
        (M::RootChanged, MEMBER_CHANGED),
        (M::MainMissing, MEMBER_MISSING),
        (M::MainNotRegular, MEMBER_UNSAFE),
        (M::MainTooLarge, TEX_TOO_LARGE),
        (M::MainUnsafe, MEMBER_UNSAFE),
        (M::Changed, MEMBER_CHANGED),
        (M::PermissionDenied, MEMBER_PERMISSION),
        (M::Unsupported, MEMBER_UNSUPPORTED),
        (M::Unavailable, MEMBER_FAILED),
        (M::Cancelled, MEMBER_STATE_CHANGED),
    ];
    let mains_before = port.mains();
    for (index, (refusal, expected)) in main_cases.into_iter().enumerate() {
        port.set(PortAction::RefuseMain(refusal));
        app.press(MEMBER_ROW)?;
        wait_text(&mut app, "id:tex-project-member-error", expected)?;
        assert!(!present(&app, "id:note-tab-2")?, "{refusal:?}");
        assert_eq!(port.mains(), mains_before + index + 1);
    }
    assert_eq!(
        fs::read(fixture.path("chapters/ch1.tex")).unwrap(),
        b"\\section{One}\n"
    );

    port.set(PortAction::PanicSnapshot);
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", WORKER_PANIC)?;
    assert!(!present(&app, "id:note-tab-2")?);
    port.set(PortAction::PanicMain);
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", WORKER_PANIC)?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(app.screen().enabled("id:tex-save-copy")?);
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");

    port.set(PortAction::Normal);
    open_member(&mut app, MEMBER_ROW, "id:note-tab-2")?;
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    assert!(app.screen().enabled("id:tex-save-copy")?);
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");
    assert_eq!(port.mains(), mains_before + 12);
    assert_eq!(
        fs::read(fixture.path("chapters/ch1.tex")).unwrap(),
        b"\\section{One}\n"
    );
    Ok(())
}

#[test]
fn reading_gate_guard_cancel_lease_recovery_and_double_click() -> Result<(), String> {
    let fixture = project("member-gate", "main.tex", b"main body");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    // Second project open gives a second tab for switching without Home.
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_project(&mut app, &fixture)?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 main.tex");
    paste_tex(&mut app, "M")?;
    assert!(app.screen().enabled("id:tex-save")?);
    let snapshots_before = port.snapshots();
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    assert!(!app.screen().enabled(MEMBER_ROW)?);
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), SAVE_BLOCKED);
    assert!(!app.screen().enabled("id:tex-save-copy")?);
    // Double click while reading is blocked and spawns no second worker.
    let _ = app.press(MEMBER_ROW);
    assert_eq!(port.snapshots(), snapshots_before + 1);

    // Switching tabs cancels silently; lease remains busy until the gated
    // worker exits, and its stale finish refreshes UI after release.
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    app.next_change(std::time::Duration::from_millis(30))?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    app.press("id:note-tab-2")?;
    app.wait_for("id:tex-editor")?;
    assert!(!app.screen().enabled("id:tex-save")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    assert!(!present(&app, "id:note-tab-3")?);
    gate.release();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if app.screen().enabled("id:tex-save")? {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err("lease was not released after gated worker exit".to_owned());
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
    assert!(app.screen().enabled("id:tex-save-copy")?);
    assert!(!present(&app, "id:note-tab-3")?);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main body");
    Ok(())
}

#[test]
fn member_close_prompt_cancel_discard_and_close_origin_during_reading() -> Result<(), String> {
    let fixture = project("member-close", "main.tex", b"main");
    let member = fixture.path("chapters/ch1.tex");
    let original = fs::read(&member).unwrap();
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
    paste_tex(&mut app, "dirty")?;
    app.press("id:note-tab-close-2")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex •");
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", std::time::Duration::from_secs(2))?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex •");
    assert_eq!(editor_text(&app)?, "\\section{One}\ndirty");
    assert_eq!(fs::read(&member).unwrap(), original);
    app.press("id:note-tab-close-2")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-tab-2", std::time::Duration::from_secs(2))?;
    assert_eq!(fs::read(&member).unwrap(), original);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");

    // Closing the origin project tab (dirty prompt) cancels Reading and
    // never opens the member.
    let fixture = project("member-close-origin", "main.tex", b"main");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "dirty")?;
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(present(&app, "id:note-tab-1")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", std::time::Duration::from_secs(2))?;
    wait_text(
        &mut app,
        "id:tex-project-member-error",
        MEMBER_STATE_CHANGED,
    )?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-tab-1", std::time::Duration::from_secs(2))?;
    gate.release();
    app.next_change(std::time::Duration::from_millis(50))?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    assert_eq!(
        fs::read(fixture.path("chapters/ch1.tex")).unwrap(),
        b"\\section{One}\n"
    );
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");

    // Clean origin close during Reading cancels silently and releases the
    // lease once the gated worker exits.
    let fixture = project("member-close-origin-clean", "main.tex", b"main");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", std::time::Duration::from_secs(2))?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    assert!(!present(&app, "id:note-tab-2")?);
    gate.release();
    app.next_change(std::time::Duration::from_millis(50))?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(
        fs::read(fixture.path("chapters/ch1.tex")).unwrap(),
        b"\\section{One}\n"
    );
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main");
    port.set(PortAction::Normal);
    open_project(&mut app, &fixture)?;
    Ok(())
}

#[test]
fn reading_retry_clears_error_and_save_shortcut_is_lease_gated() -> Result<(), String> {
    let fixture = project("member-retry", "main.tex", b"main body");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "M")?;
    port.set(PortAction::RefuseSnapshot(
        TexProjectSnapshotRefusal::RootMissing,
    ));
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_MISSING)?;
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    assert!(!present(&app, "id:tex-project-member-error")?);
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), SAVE_BLOCKED);
    app.press_key("mod+s")?;
    app.next_change(std::time::Duration::from_millis(30))?;
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main body");
    assert!(present(&app, "id:tex-project-member-status")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    gate.release();
    app.wait_for("id:note-tab-2")?;
    wait_text(&mut app, "id:tex-dirty-status", CLEAN_SAVED)?;
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main body");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    assert_eq!(editor_text(&app)?, "\\section{One}\n");
    Ok(())
}

#[test]
fn reading_cancelled_by_navigation_keeps_entry_result() -> Result<(), String> {
    let fixture = project("member-nav-entry", "main.tex", b"main body");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    gate.release();
    app.next_change(std::time::Duration::from_millis(50))?;
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor_text(&app)?, "main body");
    assert!(!present(&app, "id:tex-project-member-error")?);

    // command-home is also a reachable B entry: origin becomes inactive so
    // the cancellation is silent.
    let gate = Arc::new(Gate::new());
    port.set(PortAction::GateSnapshot(gate.clone()));
    app.press(MEMBER_ROW)?;
    gate.wait_entered();
    wait_text(&mut app, "id:tex-project-member-status", MEMBER_READING)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:tex-project-member-status")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    gate.release();
    app.next_change(std::time::Duration::from_millis(50))?;
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"main body");
    Ok(())
}

#[test]
fn keyboard_enter_and_space_activate_project_rows() -> Result<(), String> {
    let fixture = project("member-keyboard", "main.tex", b"main body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    // Focus the editor, then move backward to the last focusable row (member).
    app.paste("id:tex-editor", &nsh_core::PasteEvent::new(""))?;
    for _ in 0..3 {
        app.press_key("shift+tab")?;
    }
    app.press_key("enter")?;
    app.wait_for("id:note-tab-2")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 ch1.tex");
    // Focus editor again; two backward stops reach the main row.
    app.paste("id:tex-editor", &nsh_core::PasteEvent::new(""))?;
    for _ in 0..2 {
        app.press_key("shift+tab")?;
    }
    app.press_key("space")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(editor_text(&app)?, "main body");
    assert!(!present(&app, "id:note-tab-3")?);
    Ok(())
}

#[test]
fn layout_six_locales_420_reading_and_error_wrap_without_overflow() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let fixture = project(&format!("member-layout-{locale}"), "main.tex", b"main");
        fixture.write(&format!("chapters/{}.tex", "n".repeat(180)), b"long");
        let port = ScriptedMemberPort::new();
        let mut app = start(locale, 420.0, 640.0, port.clone(), None)?;
        open_project(&mut app, &fixture)?;
        fs::remove_file(fixture.path("chapters/ch1.tex")).unwrap();
        let gate = Arc::new(Gate::new());
        port.set(PortAction::GateSnapshot(gate.clone()));
        app.press(MEMBER_ROW)?;
        gate.wait_entered();
        app.wait_for("id:tex-project-member-status")?;
        let status = app
            .screen()
            .layout("id:tex-project-member-status")?
            .expect("member status");
        assert!(status.bounds.origin.x.0 >= 0.0, "{locale}");
        assert!(
            status.bounds.origin.x.0 + status.bounds.size.width.0 <= 420.5,
            "{locale} status width"
        );
        let tree = app
            .screen()
            .layout("id:tex-project-panel-tree")?
            .expect("tree");
        assert!(
            tree.bounds.origin.x.0 + tree.bounds.size.width.0 <= 420.5,
            "{locale}"
        );
        gate.release();
        app.wait_for("id:tex-project-member-error")?;
        let error = app
            .screen()
            .layout("id:tex-project-member-error")?
            .expect("member error");
        assert!(error.bounds.origin.x.0 >= 0.0, "{locale}");
        assert!(
            error.bounds.origin.x.0 + error.bounds.size.width.0 <= 420.5,
            "{locale} error width"
        );
        let error_text = text(&app, "id:tex-project-member-error");
        assert!(!error_text.is_empty(), "{locale}");
        if locale == "en" {
            assert_eq!(error_text, MEMBER_MISSING);
        }
        let editor = app.screen().layout("id:tex-editor")?.expect("editor");
        assert!(editor.bounds.size.height.0 >= 60.0, "{locale} editor");
        assert!(!present(&app, "id:note-tab-2")?);
    }
    Ok(())
}

#[test]
fn outline_open_survives_member_worker_failure_and_panic() -> Result<(), String> {
    let fixture = project("member-outline-fail", "main.tex", b"\\section{Main}\n");
    let port = ScriptedMemberPort::new();
    let mut app = start("en", 960.0, 640.0, port.clone(), None)?;
    open_project(&mut app, &fixture)?;
    app.press("id:tex-outline-toggle")?;
    app.wait_for("id:tex-outline-item-0")?;
    assert!(text(&app, "id:tex-outline-item-0").contains("Main"));

    port.set(PortAction::RefuseSnapshot(
        TexProjectSnapshotRefusal::RootMissing,
    ));
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", MEMBER_MISSING)?;
    assert!(present(&app, "id:tex-outline-panel")?);
    assert!(text(&app, "id:tex-outline-item-0").contains("Main"));
    assert!(!present(&app, "id:note-tab-2")?);

    port.set(PortAction::PanicSnapshot);
    app.press(MEMBER_ROW)?;
    wait_text(&mut app, "id:tex-project-member-error", WORKER_PANIC)?;
    assert!(present(&app, "id:tex-outline-panel")?);
    assert!(text(&app, "id:tex-outline-item-0").contains("Main"));
    assert!(!present(&app, "id:note-tab-2")?);

    port.set(PortAction::Normal);
    app.press(MEMBER_ROW)?;
    app.wait_for("id:note-tab-2")?;
    assert!(!present(&app, "id:tex-outline-panel")?);
    assert!(!present(&app, "id:tex-project-member-error")?);
    app.press("id:tex-outline-toggle")?;
    app.wait_for("id:tex-outline-item-0")?;
    assert!(text(&app, "id:tex-outline-item-0").contains("One"));
    Ok(())
}
