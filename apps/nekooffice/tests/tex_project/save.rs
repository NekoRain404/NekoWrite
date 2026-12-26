use super::*;

const CLEAN_SAVED: &str = "No unsaved changes (saved to file).";
const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";
const SAVED_OVERWRITE: &str = "Saved to the file.";
const BOUND_REASON: &str = "No unsaved changes.";
const COPY_SAVED: &str = "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.";
const CHANGED: &str = "The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.";

#[test]
fn clean_bound_tab_edits_save_without_picker_and_updates_baseline() -> Result<(), String> {
    let fixture = project("bound-clean", "main.tex", b"\\documentclass{article}\n");
    let original = fs::read(fixture.path("main.tex")).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert_eq!(text(&app, "id:tex-save"), "Save");
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND_REASON);
    assert!(present(&app, "id:tex-save-copy")?);
    assert!(app.screen().enabled("id:tex-save-copy")?);
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), original);

    let requests_before = app.screen().file_requests().len();
    paste_tex(&mut app, "X")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    assert!(app.screen().enabled("id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    let mut expected = original.clone();
    expected.extend_from_slice(b"X");
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), expected);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert!(!app.screen().enabled("id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND_REASON);

    paste_tex(&mut app, "Y")?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    expected.extend_from_slice(b"Y");
    assert_eq!(fs::read(fixture.path("main.tex")).unwrap(), expected);
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    Ok(())
}

#[test]
fn project_main_save_preserves_bom_crlf_cr_mixed_missing_newline_and_unknown() -> Result<(), String>
{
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
        let fixture = project(&format!("bytes-{label}"), "main.tex", raw);
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_project(&mut app, &fixture)?;
        let requests_before = app.screen().file_requests().len();
        paste_tex(&mut app, "Z")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
        let mut expected = raw.to_vec();
        expected.push(b'Z');
        assert_eq!(
            fs::read(fixture.path("main.tex")).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(
            app.screen().file_requests().len(),
            requests_before,
            "{label}"
        );
        assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED, "{label}");
    }
    Ok(())
}

#[test]
fn nested_main_binds_relative_target_and_overwrites_nested_file() -> Result<(), String> {
    let fixture = Fixture::new("nested-main-save");
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"chapters/main.tex\"\nprovider = \"embedded-tectonic\"\noutput = \"main.pdf\"\n",
    );
    let original = b"\\section{Nested}\r\n".to_vec();
    fixture.write("chapters/main.tex", &original);
    fixture.write("chapters/other.tex", b"other");
    let target = fixture.path("chapters/main.tex");
    let parent = target.parent().unwrap().to_path_buf();
    assert_replace_fixture(&parent, &target)?;
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert_eq!(text(&app, "id:tex-project-panel-main"), "chapters/main.tex");
    let requests_before = app.screen().file_requests().len();
    paste_tex(&mut app, "Z")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    let mut expected = original;
    expected.push(b'Z');
    assert_eq!(fs::read(&target).unwrap(), expected);
    assert_eq!(
        fs::read(fixture.path("chapters/other.tex")).unwrap(),
        b"other"
    );
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    Ok(())
}

#[test]
fn save_copy_keeps_binding_and_main_then_save_still_overwrites_main() -> Result<(), String> {
    let fixture = project("save-copy-binding", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let copy = fixture.path("copy.tex");
    let original = fs::read(&main).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "A")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    app.on_pick_save_path(Some(copy.clone()))?;
    app.press("id:tex-save-copy")?;
    wait_text(&mut app, "id:tex-save-copy-status", COPY_SAVED)?;
    assert_eq!(fs::read(&copy).unwrap(), b"bodyA");
    assert_eq!(fs::read(&main).unwrap(), original);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(app.screen().enabled("id:tex-save")?);

    let requests_before = app.screen().file_requests().len();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(fs::read(&main).unwrap(), b"bodyA");
    assert_eq!(fs::read(&copy).unwrap(), b"bodyA");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);

    paste_tex(&mut app, "B")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(fs::read(&main).unwrap(), b"bodyAB");
    assert_eq!(fs::read(&copy).unwrap(), b"bodyA");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    Ok(())
}

#[test]
fn two_tabs_same_main_second_stale_save_reports_changed_without_write() -> Result<(), String> {
    let fixture = project("two-tabs", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_project(&mut app, &fixture)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert_eq!(text(&app, "id:note-tab-2"), "#2 main.tex");
    paste_tex(&mut app, "second")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&main).unwrap(), b"bodysecond");

    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;
    paste_tex(&mut app, "first")?;
    let requests_before = app.screen().file_requests().len();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", CHANGED)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(fs::read(&main).unwrap(), b"bodysecond");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(app.screen().enabled("id:tex-save")?);
    Ok(())
}
