use super::*;

struct ScriptedSnapshotPort {
    refusal: nekooffice_platform::tex_project::TexProjectSnapshotRefusal,
}
impl TexProjectPort for ScriptedSnapshotPort {
    fn read_snapshot(
        &self,
        _request: &TexProjectSnapshotRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        TexProjectSnapshotOutcome::Refused(self.refusal)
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

struct MainRefusalPort {
    refusal: nekooffice_platform::tex_project::TexProjectMainRefusal,
}
impl TexProjectPort for MainRefusalPort {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        LinuxTexProjectPort::new().read_snapshot(request, cancel)
    }
    fn read_main(
        &self,
        _request: &TexProjectMainRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectMainOutcome {
        TexProjectMainOutcome::Refused(self.refusal)
    }
}

struct PanicPort;
impl TexProjectPort for PanicPort {
    fn read_snapshot(
        &self,
        _request: &TexProjectSnapshotRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        panic!("scripted project snapshot panic");
    }
    fn read_main(
        &self,
        _request: &TexProjectMainRequest,
        _cancel: &nekooffice_platform::CancelFlag,
    ) -> TexProjectMainOutcome {
        panic!("scripted project main panic");
    }
}

#[test]
fn snapshot_refusals_map_to_exact_messages() -> Result<(), String> {
    use nekooffice_platform::tex_project::TexProjectSnapshotRefusal as R;
    let fixture = project("refusal-map", "main.tex", b"x");
    let cases = [
        (
            R::RootMissing,
            "The selected folder no longer exists; no project tab was opened.",
        ),
        (
            R::RootNotDirectory,
            "The selected path is not a folder; no project tab was opened.",
        ),
        (
            R::UnsafePath,
            "The project contains an unsafe path; it was not followed and no project tab was opened.",
        ),
        (
            R::PermissionDenied,
            "The project folder could not be read: permission denied; no project tab was opened.",
        ),
        (
            R::Unsupported,
            "This system cannot safely read the project folder; no fallback was attempted and no project tab was opened.",
        ),
        (
            R::ConfigTooLarge,
            "nekooffice.toml is too large; no project tab was opened.",
        ),
        (
            R::Unavailable,
            "The project folder could not be read; no project tab was opened.",
        ),
        (
            R::Changed,
            "The project changed while it was being read; no project tab was opened. Try again.",
        ),
        (
            R::Unsafe,
            "The project contains an unsafe path; it was not followed and no project tab was opened.",
        ),
    ];
    for (refusal, expected) in cases {
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(ScriptedSnapshotPort { refusal }),
            None,
        )?;
        pick_folder(&mut app, &fixture.root)?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-tab-1")?);
    }
    Ok(())
}

#[test]
fn main_refusals_map_to_exact_messages_and_worker_panic_is_safe() -> Result<(), String> {
    use nekooffice_platform::tex_project::TexProjectMainRefusal as R;
    let fixture = project("main-refusal-map", "main.tex", b"x");
    let cases = [
        (
            R::RootChanged,
            "The project changed while it was being read; no project tab was opened. Try again.",
        ),
        (
            R::MainMissing,
            "The configured main file is not present in the project file tree; no project tab was opened.",
        ),
        (
            R::MainNotRegular,
            "The configured main file is not a safe regular file inside the project; no project tab was opened.",
        ),
        (
            R::MainUnsafe,
            "The configured main file is not a safe regular file inside the project; no project tab was opened.",
        ),
        (
            R::MainTooLarge,
            "The selected file exceeds the memory-only open limit; no tab was opened.",
        ),
        (
            R::Changed,
            "The project changed while it was being read; no project tab was opened. Try again.",
        ),
        (
            R::PermissionDenied,
            "The project folder could not be read: permission denied; no project tab was opened.",
        ),
        (
            R::Unsupported,
            "This system cannot safely read the project folder; no fallback was attempted and no project tab was opened.",
        ),
        (
            R::Unavailable,
            "The project folder could not be read; no project tab was opened.",
        ),
    ];
    for (refusal, expected) in cases {
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(MainRefusalPort { refusal }),
            None,
        )?;
        pick_folder(&mut app, &fixture.root)?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    }
    let mut app = start("en", 960.0, 640.0, Arc::new(PanicPort), None)?;
    pick_folder(&mut app, &fixture.root)?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The file open worker stopped unexpectedly; no tab was added.",
    )?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn multi_path_invalid_and_tree_row_depth_names_excluded_main() -> Result<(), String> {
    let fixture = project("rows", "main.tex", b"body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    app.on_pick_paths(vec![fixture.root.clone(), fixture.root.clone()])?;
    app.press("id:note-home-open-latex-folder")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The selected folder path is not valid; no project tab was opened.",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);

    pick_folder(&mut app, &fixture.root)?;
    app.wait_for("id:tex-project-confirm-panel")?;
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    assert!(!present(&app, "id:note-new-failed")?);
    let expected = [
        ".github",
        "workflow.yml",
        "chapters",
        "ch1.tex",
        "main.tex",
        "nekooffice.toml",
        "refs.bib",
        "targets",
        "keep.txt",
    ];
    for (index, name) in expected.iter().enumerate() {
        let selector = format!("id:tex-project-row-{index}");
        assert_eq!(text(&app, &selector), *name, "row {index}");
    }
    assert!(
        expected
            .iter()
            .all(|n| !matches!(*n, ".nekooffice" | ".git" | "node_modules" | "target"))
    );
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(text(&app, "id:tex-project-panel"), "Project files");
    assert_eq!(text(&app, "id:tex-project-panel-row-3"), "ch1.tex");
    assert_eq!(text(&app, "id:tex-project-panel-main"), "main.tex");
    assert_eq!(text(&app, "id:tex-project-panel-main-label"), "Main file");
    Ok(())
}

#[test]
fn truncated_tree_notice_and_long_names_layout() -> Result<(), String> {
    let fixture = Fixture::new("truncated");
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
    );
    fixture.write("main.tex", b"x");
    let long = format!("{}.tex", "n".repeat(180));
    fixture.write(&long, b"x");
    for i in 0..512 {
        fixture.write(&format!("f{i:04}.tex"), b"x");
    }
    let mut app = start(
        "ja",
        420.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    assert!(present(&app, "id:tex-project-truncated")?);
    assert_eq!(
        text(&app, "id:tex-project-truncated"),
        "ファイルツリーは切り詰められました。一部のみ表示しています。"
    );
    let tree = app.screen().layout("id:tex-project-tree")?.expect("tree");
    assert!(tree.bounds.origin.x.0 + tree.bounds.size.width.0 <= 420.5);
    assert!(app.screen().enabled("id:tex-project-confirm")?);
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert!(present(&app, "id:tex-project-panel-truncated")?);
    let panel = app
        .screen()
        .layout("id:tex-project-panel-tree")?
        .expect("panel");
    assert!(panel.bounds.origin.x.0 + panel.bounds.size.width.0 <= 420.5);
    let editor = app.screen().layout("id:tex-editor")?.expect("editor");
    assert!(editor.bounds.size.height.0 >= 60.0);
    Ok(())
}

#[test]
fn explicit_save_copy_inside_project_leaves_main_untouched() -> Result<(), String> {
    let fixture = project("save-copy", "main.tex", b"body");
    let before = fs::read(fixture.path("main.tex")).unwrap();
    let target = fixture.path("copy.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), before);
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:tex-save-copy")?;
    wait_text(
        &mut app,
        "id:tex-save-copy-status",
        "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.",
    )?;
    assert_eq!(fs::read(&target).unwrap(), b"body");
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), before);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");
    assert!(!app.screen().enabled("id:tex-save")?);
    assert!(present(&app, "id:tex-project-panel")?);
    Ok(())
}

struct MutableLocale {
    tag: Arc<Mutex<String>>,
}
impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(&self.tag.lock().unwrap()).expect("tag"),
        ])
    }
    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

#[test]
fn live_locale_switch_updates_confirm_and_panel_copy_and_accessibility() -> Result<(), String> {
    let fixture = project("live-locale", "main.tex", b"body");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(Arc::new(MutableLocale { tag: tag.clone() }))
        .with_tex_project_port(Arc::new(LinuxTexProjectPort::new()));
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|e| e.to_string())?;
    app.answer_picks_myself();
    app.wait_for("id:page-home")?;
    open_to_confirm(&mut app, &fixture)?;
    let cases = [
        (
            "en",
            "Open LaTeX project",
            "Project files",
            "Open main file",
        ),
        ("zh-CN", "打开 LaTeX 项目", "项目文件", "打开主文件"),
        ("zh-TW", "開啟 LaTeX 專案", "專案檔案", "開啟主檔案"),
        (
            "ja",
            "LaTeX プロジェクトを開く",
            "プロジェクトファイル",
            "メインファイルを開く",
        ),
        (
            "ko",
            "LaTeX 프로젝트 열기",
            "프로젝트 파일",
            "기본 파일 열기",
        ),
        (
            "es",
            "Abrir proyecto de LaTeX",
            "Archivos del proyecto",
            "Abrir archivo principal",
        ),
    ];
    for (index, (locale, title, tree, confirm)) in cases.iter().enumerate() {
        if index > 0 {
            *tag.lock().unwrap() = (*locale).to_owned();
            app.set_environment("locale-bg", |e| {
                e.lifecycle = nsh_core::platform::Lifecycle::Background
            })?;
            app.set_environment("locale-fg", |e| {
                e.lifecycle = nsh_core::platform::Lifecycle::Active
            })?;
        }
        wait_text(&mut app, "id:tex-project-confirm-title", title)?;
        wait_text(&mut app, "id:tex-project-tree", tree)?;
        assert_eq!(
            app.screen()
                .accessibility(Some("id:tex-project-confirm"))?
                .expect("confirm")
                .name,
            *confirm,
            "{locale}"
        );
        assert_eq!(
            app.screen()
                .accessibility(Some("id:tex-project-confirm-panel"))?
                .expect("panel")
                .name,
            *title,
            "{locale}"
        );
    }
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    let last = cases.last().expect("cases");
    assert_eq!(text(&app, "id:tex-project-panel"), last.2);
    assert_eq!(text(&app, "id:tex-project-panel-label"), last.2);
    assert_eq!(
        text(&app, "id:tex-project-panel-main-label"),
        "Archivo principal"
    );
    Ok(())
}

#[test]
fn panel_open_and_dirty_prompt_clear_confirm_state() -> Result<(), String> {
    let fixture = project("guard-panel", "main.tex", b"body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);

    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    app.paste("id:tex-editor", &nsh_core::PasteEvent::new("dirty-body"))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:note-tab-2")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", std::time::Duration::from_secs(2))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().enabled("id:note-home-open-latex-folder")?);
    Ok(())
}

#[test]
fn edited_project_main_overwrites_main_without_picker() -> Result<(), String> {
    let fixture = project("overwrite-main", "main.tex", b"body");
    let before = fs::read(fixture.path("main.tex")).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:tex-project-confirm")?;
    app.wait_for("id:tex-editor")?;
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), before);
    paste_tex(&mut app, "edited")?;
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "Unsaved changes — not saved to file."
    );
    let requests_before = app.screen().file_requests().len();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", "Saved to the file.")?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), b"bodyedited");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert_eq!(text(&app, "id:tex-save-reason"), "No unsaved changes.");
    assert!(present(&app, "id:tex-project-panel")?);
    Ok(())
}
