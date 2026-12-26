//! NKO-107/106/119 read-only TeX project folder baseline: real Home flow.

#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nekooffice_platform::tex_project::{
    TexProjectMainOutcome, TexProjectMainRequest, TexProjectPort, TexProjectSnapshotOutcome,
    TexProjectSnapshotRequest,
};
use nekooffice_platform::{
    ExistingFileCheckPort, LinuxExistingFilePort, LinuxExistingFileReplacePort,
    LinuxSelectedFilePort, LinuxTexProjectPort,
};
use nsh_core::file_dialog::{FileRequest, OpenDialogKind};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = base.join(format!(
            "nko-app-project-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        Self { root }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    fn write(&self, rel: &str, bytes: &[u8]) {
        if let Some(parent) = self.path(rel).parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(self.path(rel), bytes).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        restore_permissions(&self.root);
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn restore_permissions(path: &Path) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if metadata.is_dir() {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                restore_permissions(&entry.path());
            }
        }
    } else if metadata.is_file() {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
}

fn effective_uid() -> u32 {
    let status = fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let line = status
        .lines()
        .find(|line| line.starts_with("Uid:"))
        .expect("Uid line");
    line.split_whitespace()
        .nth(2)
        .expect("effective uid")
        .parse()
        .expect("parse effective uid")
}

fn assert_no_xattrs(path: &Path, label: &str) -> Result<(), String> {
    let output = match Command::new("getfattr")
        .args(["-d", "-m", "-", "--absolute-names"])
        .arg(path)
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "blocked: getfattr unavailable; skipping xattr fixture validation for {label}"
            );
            return Ok(());
        }
        Err(error) => return Err(format!("{label}: run getfattr: {error}")),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not supported") || stderr.contains("Operation not supported") {
            eprintln!("blocked: xattr unsupported for {label}: {stderr}");
            return Ok(());
        }
        return Err(format!("{label}: getfattr failed: {stderr}"));
    }
    if !output.stdout.is_empty() {
        return Err(format!(
            "{label}: fixture has xattrs: {}",
            String::from_utf8_lossy(&output.stdout)
        ));
    }
    let acl = match Command::new("getfattr")
        .args(["-n", "system.posix_acl_default", "--absolute-names"])
        .arg(path)
        .output()
    {
        Ok(acl) => acl,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("blocked: getfattr unavailable; skipping ACL fixture validation for {label}");
            return Ok(());
        }
        Err(error) => return Err(format!("{label}: run getfattr ACL: {error}")),
    };
    if acl.status.success() {
        return Err(format!("{label}: fixture has a default POSIX ACL"));
    }
    let stderr = String::from_utf8_lossy(&acl.stderr);
    if !(stderr.contains("No such attribute") || stderr.contains("not supported")) {
        return Err(format!("{label}: getfattr ACL failed: {stderr}"));
    }
    Ok(())
}

fn assert_replace_fixture(parent: &Path, target: &Path) -> Result<(), String> {
    let parent_meta =
        fs::symlink_metadata(parent).map_err(|error| format!("parent stat: {error}"))?;
    if !parent_meta.is_dir() {
        return Err("replace fixture parent is not a directory".to_owned());
    }
    let euid = effective_uid();
    if parent_meta.uid() != euid {
        return Err(format!(
            "replace fixture parent owner {} != effective uid {euid}",
            parent_meta.uid()
        ));
    }
    if parent_meta.mode() & 0o022 != 0 || parent_meta.mode() & 0o7000 != 0 {
        return Err(format!(
            "replace fixture parent mode unsafe: {:o}",
            parent_meta.mode()
        ));
    }
    assert_no_xattrs(parent, "replace fixture parent")?;
    let output = Command::new("stat")
        .args(["-f", "-c", "%T"])
        .arg(parent)
        .output()
        .map_err(|error| format!("run stat -f: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "stat -f failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let fs_type = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !matches!(
        fs_type.as_str(),
        "ext2/ext3" | "ext4" | "btrfs" | "xfs" | "f2fs"
    ) {
        return Err(format!(
            "replace fixture fs type {fs_type:?} is not ext/btrfs/xfs/f2fs"
        ));
    }
    let target_meta =
        fs::symlink_metadata(target).map_err(|error| format!("target stat: {error}"))?;
    if !target_meta.is_file() || target_meta.nlink() != 1 {
        return Err("replace fixture target is not one regular single-link file".to_owned());
    }
    if target_meta.uid() != euid {
        return Err(format!(
            "replace fixture target owner {} != effective uid {euid}",
            target_meta.uid()
        ));
    }
    if target_meta.mode() & 0o022 != 0 || target_meta.mode() & 0o7000 != 0 {
        return Err(format!(
            "replace fixture target mode unsafe: {:o}",
            target_meta.mode()
        ));
    }
    assert_no_xattrs(target, "replace fixture target")?;
    Ok(())
}

fn project(name: &str, main: &str, body: &[u8]) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.write(
        "nekooffice.toml",
        format!("schema = 1\nmain = \"{main}\"\nprovider = \"embedded-tectonic\"\noutput = \"main.pdf\"\n").as_bytes(),
    );
    fixture.write(main, body);
    fixture.write("chapters/ch1.tex", b"\\section{One}\n");
    fixture.write("refs.bib", b"@book{x}");
    fixture.write(".nekooffice/marker", b"hidden");
    fixture.write(".github/workflow.yml", b"x");
    fixture.write("targets/keep.txt", b"x");
    let target = fixture.path(main);
    let parent = target.parent().expect("main parent").to_path_buf();
    assert_replace_fixture(&parent, &target).expect("real replace fixture must be valid");
    fixture
}

struct AbsentProbe;
impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

struct FixedLocale(&'static str);
impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(self.0).expect("tag"),
        ])
    }
    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn start(
    locale: &'static str,
    width: f32,
    height: f32,
    port: Arc<dyn TexProjectPort>,
    documents: Option<u64>,
) -> Result<Headless, String> {
    start_with_ports(
        locale,
        width,
        height,
        port,
        documents,
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(LinuxExistingFileReplacePort::new()),
    )
}

fn start_with_ports(
    locale: &'static str,
    width: f32,
    height: f32,
    port: Arc<dyn TexProjectPort>,
    documents: Option<u64>,
    existing: Arc<dyn ExistingFileCheckPort>,
    replace: Arc<dyn nekooffice_platform::existing_file_replace::ExistingFileReplacePort>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(Arc::new(FixedLocale(locale)))
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_existing_file_port(existing)
        .with_existing_file_replace_port(replace)
        .with_tex_project_port(port);
    if let Some(documents) = documents {
        props = props.with_note_sequence_seed(documents, documents);
    }
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(height)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.answer_picks_myself();
    app.wait_for("id:bootstrap-root")?;
    app.wait_for("id:page-home")?;
    Ok(app)
}

fn text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if text(app, selector) == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("timeout {selector}: got {:?}", text(app, selector)));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn pick_folder(app: &mut Headless, path: &Path) -> Result<(), String> {
    app.on_pick_paths(vec![path.to_path_buf()])?;
    app.press("id:note-home-open-latex-folder")?;
    Ok(())
}

fn open_to_confirm(app: &mut Headless, fixture: &Fixture) -> Result<(), String> {
    pick_folder(app, &fixture.root)?;
    app.wait_for("id:tex-project-confirm-panel")?;
    Ok(())
}

fn open_project(app: &mut Headless, fixture: &Fixture) -> Result<(), String> {
    open_to_confirm(app, fixture)?;
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    Ok(())
}

fn paste_tex(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:tex-editor", &nsh_core::PasteEvent::new(text))
}

#[test]
fn home_folder_button_request_shape_cancel_and_error_disabled() -> Result<(), String> {
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    assert_eq!(
        text(&app, "id:note-home-open-latex-folder"),
        "Open LaTeX folder…"
    );
    app.on_pick_paths(Vec::new())?;
    app.press("id:note-home-open-latex-folder")?;
    let requests = app.screen().file_requests();
    assert_eq!(requests.len(), 1);
    match &requests[0] {
        FileRequest::OpenDialog(dialog) => {
            assert_eq!(dialog.kind, OpenDialogKind::Folders);
            assert!(!dialog.multiple);
            assert!(dialog.picks_folders());
            assert!(!dialog.picks_files());
            assert!(dialog.filters.is_empty());
        }
        other => return Err(format!("expected folder dialog, got {other:?}")),
    }
    wait_text(
        &mut app,
        "id:note-open-status",
        "Project open cancelled; no project tab was added.",
    )?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);

    // invalid path via real picker result
    app.on_pick_paths(vec![PathBuf::from("relative-dir")])?;
    app.press("id:note-home-open-latex-folder")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The selected folder path is not valid; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn real_project_confirm_enabled_act_creates_bound_tab_tree_and_no_memory_badge()
-> Result<(), String> {
    let fixture = project(
        "happy",
        "main.tex",
        "\\documentclass{article}\r\n\\unknown{文}\n".as_bytes(),
    );
    let before = fs::read(fixture.path("main.tex")).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert_eq!(
        text(&app, "id:tex-project-confirm-title"),
        "Open LaTeX project"
    );
    assert_eq!(text(&app, "id:tex-project-main-label"), "Main file");
    assert_eq!(text(&app, "id:tex-project-main"), "main.tex");
    assert_eq!(text(&app, "id:tex-project-tree"), "Project files");
    assert!(app.screen().enabled("id:tex-project-confirm")?);
    assert!(app.screen().enabled("id:tex-project-cancel")?);
    assert!(!app.screen().enabled("id:note-home-open-latex-folder")?);
    for selector in [
        "id:tex-project-row-0",
        "id:tex-project-row-1",
        "id:tex-project-row-2",
    ] {
        assert!(present(&app, selector)?, "{selector}");
    }
    assert!(!text(&app, "id:tex-project-tree").contains(".nekooffice"));
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert_eq!(text(&app, "id:tex-save"), "Save");
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");
    assert!(present(&app, "id:tex-save-copy")?);
    assert!(app.screen().enabled("id:tex-save-copy")?);
    assert_eq!(
        app.screen().input_field_text("id:tex-editor")?,
        Some(
            "\\documentclass{article}\n\\unknown{文}\n"
                .to_owned()
                .as_str()
        )
    );
    assert!(present(&app, "id:tex-project-panel")?);
    assert_eq!(text(&app, "id:tex-project-panel-label"), "Project files");
    assert!(text(&app, "id:tex-project-panel-main").contains("main.tex"));
    assert!(present(&app, "id:tex-project-panel-row-0")?);
    for bad in [
        "id:tex-compile",
        "id:tex-preview",
        "id:tex-log",
        "id:tex-watch",
        "id:tex-bibtex",
    ] {
        assert!(!present(&app, bad)?, "{bad} must not exist");
    }
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), before);
    Ok(())
}

#[test]
fn confirm_cancel_drops_prepared_and_restores_home() -> Result<(), String> {
    let fixture = project("cancel-confirm", "main.tex", b"x");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    assert!(app.screen().enabled("id:tex-project-cancel")?);
    app.press("id:tex-project-cancel")?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "Project open cancelled; no project tab was added.",
    )?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    Ok(())
}

struct Gate {
    state: Mutex<(bool, bool)>,
    cv: Condvar,
}
impl Gate {
    fn new() -> Self {
        Self {
            state: Mutex::new((false, false)),
            cv: Condvar::new(),
        }
    }
    fn enter_and_wait(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.cv.notify_all();
        while !state.1 {
            state = self.cv.wait(state).unwrap();
        }
    }
    fn wait_entered(&self) {
        let mut state = self.state.lock().unwrap();
        while !state.0 {
            state = self.cv.wait(state).unwrap();
        }
    }
    fn release(&self) {
        let mut state = self.state.lock().unwrap();
        state.1 = true;
        self.cv.notify_all();
    }
}

struct GatedPort {
    inner: LinuxTexProjectPort,
    gate: Arc<Gate>,
}
impl TexProjectPort for GatedPort {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        self.gate.enter_and_wait();
        self.inner.read_snapshot(request, cancel)
    }
    fn read_main(
        &self,
        request: &TexProjectMainRequest,
        cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectMainOutcome {
        self.inner.read_main(request, cancel)
    }
}

#[test]
fn dynamic_pending_reading_confirm_copy_and_confirm_hides_pending() -> Result<(), String> {
    let fixture = project("dynamic", "main.tex", b"body");
    let gate = Arc::new(Gate::new());
    let port = Arc::new(GatedPort {
        inner: LinuxTexProjectPort::new(),
        gate: gate.clone(),
    });
    let mut app = start("en", 960.0, 640.0, port, None)?;
    pick_folder(&mut app, &fixture.root)?;
    gate.wait_entered();
    wait_text(
        &mut app,
        "id:note-open-reading",
        "Reading the project folder…",
    )?;
    assert!(!present(&app, "id:note-open-pending")?);
    gate.release();
    app.wait_for("id:tex-project-confirm-panel")?;
    assert!(!present(&app, "id:note-open-reading")?);
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(app.screen().enabled("id:tex-project-confirm")?);
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(
        app.screen().input_field_text("id:tex-editor")?,
        Some("body".to_owned().as_str())
    );
    Ok(())
}

#[test]
fn invalid_config_and_lookup_errors_map_and_create_no_tab() -> Result<(), String> {
    let fixture = project("bad-config", "main.tex", b"x");
    fixture.write(
        "nekooffice.toml",
        b"schema = 2\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
    );
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    pick_folder(&mut app, &fixture.root)?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "nekooffice.toml uses an unsupported schema; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);

    let fixture = project("missing-main", "main.tex", b"x");
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"missing.tex\"\nprovider = \"embedded-tectonic\"\n",
    );
    pick_folder(&mut app, &fixture.root)?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The configured main file is not present in the project file tree; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);

    let fixture = project("shell", "main.tex", b"x");
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"main.tex\"\nprovider = \"auto\"\n",
    );
    pick_folder(&mut app, &fixture.root)?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "nekooffice.toml is invalid; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn confirm_sequence_exhaustion_clears_state_sets_error_and_keeps_error() -> Result<(), String> {
    let fixture = project("exhaust", "main.tex", b"x");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        Some(u64::MAX),
    )?;
    open_to_confirm(&mut app, &fixture)?;
    assert!(app.screen().enabled("id:tex-project-confirm")?);
    app.press("id:tex-project-confirm")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The in-memory open sequence is exhausted; no tab was opened.",
    )?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    app.next_change(std::time::Duration::from_millis(20))?;
    assert_eq!(
        text(&app, "id:note-open-error"),
        "The in-memory open sequence is exhausted; no tab was opened."
    );
    Ok(())
}

#[test]
fn navigation_during_reading_fails_closed_and_restores_home() -> Result<(), String> {
    let fixture = project("stale", "main.tex", b"x");
    let gate = Arc::new(Gate::new());
    let port = Arc::new(GatedPort {
        inner: LinuxTexProjectPort::new(),
        gate: gate.clone(),
    });
    let mut app = start("en", 960.0, 640.0, port, None)?;
    pick_folder(&mut app, &fixture.root)?;
    gate.wait_entered();
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    gate.release();
    app.next_change(std::time::Duration::from_millis(50))?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    Ok(())
}

#[test]
fn layout_en_960_and_five_locales_420_confirm_and_tree_stay_reachable() -> Result<(), String> {
    for (locale, width) in [
        ("en", 960.0),
        ("zh-CN", 420.0),
        ("zh-TW", 420.0),
        ("ja", 420.0),
        ("ko", 420.0),
        ("es", 420.0),
    ] {
        let fixture = project(&format!("layout-{locale}"), "main.tex", b"body");
        let mut app = start(
            locale,
            width,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_to_confirm(&mut app, &fixture)?;
        let confirm = app
            .screen()
            .layout("id:tex-project-confirm")?
            .expect("confirm layout");
        assert!(confirm.bounds.origin.x.0 >= 0.0, "{locale}");
        assert!(
            confirm.bounds.origin.x.0 + confirm.bounds.size.width.0 <= width + 0.5,
            "{locale} confirm width"
        );
        assert!(present(&app, "id:tex-project-confirm-panel")?);
        app.press("id:tex-project-confirm")?;
        app.wait_for("id:tex-editor")?;
        assert!(present(&app, "id:tex-project-panel")?);
        let editor = app.screen().layout("id:tex-editor")?.expect("editor");
        assert!(editor.bounds.size.height.0 >= 60.0, "{locale} editor");
    }
    Ok(())
}

#[test]
fn default_unavailable_port_maps_failed_without_tab() -> Result<(), String> {
    let fixture = project("unavailable", "main.tex", b"x");
    let mut app = start("en", 960.0, 640.0, Arc::new(UnavailableProjectPort), None)?;
    pick_folder(&mut app, &fixture.root)?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The project folder could not be read; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    Ok(())
}

struct UnavailableProjectPort;
impl TexProjectPort for UnavailableProjectPort {
    fn read_snapshot(
        &self,
        _request: &TexProjectSnapshotRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        TexProjectSnapshotOutcome::Refused(
            nekooffice_platform::tex_project::TexProjectSnapshotRefusal::Unavailable,
        )
    }
    fn read_main(
        &self,
        _request: &TexProjectMainRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectMainOutcome {
        TexProjectMainOutcome::Refused(
            nekooffice_platform::tex_project::TexProjectMainRefusal::Unavailable,
        )
    }
}

#[test]
fn navigating_away_during_confirm_clears_prepared_and_restores_home() -> Result<(), String> {
    let fixture = project("confirm-nav", "main.tex", b"x");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.next_change(std::time::Duration::from_millis(20))?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    Ok(())
}

#[path = "tex_project/advanced.rs"]
mod advanced;
#[path = "tex_project/member.rs"]
mod member;
#[path = "tex_project/member_save.rs"]
mod member_save;
#[path = "tex_project/save.rs"]
mod save;
#[path = "tex_project/save_conflicts.rs"]
mod save_conflicts;
#[path = "tex_project/save_guards.rs"]
mod save_guards;
