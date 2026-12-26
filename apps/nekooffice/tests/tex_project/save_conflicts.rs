use super::*;

use std::os::unix::fs::symlink;

const CHANGED: &str = "The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.";
const MISSING: &str = "The saved file or its folder no longer exists; nothing was overwritten. Your edits are still unsaved.";
const UNSAFE: &str = "The saved file or its folder is not safe for replacement; nothing was overwritten. Your edits are still unsaved.";
const PERMISSION: &str = "The file could not be overwritten: permission denied; nothing was overwritten. Your edits are still unsaved.";
const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";

fn open_edited(app: &mut Headless, fixture: &Fixture) -> Result<(), String> {
    open_project(app, fixture)?;
    paste_tex(app, "edit")
}

fn sibling(root: &Path, suffix: &str) -> PathBuf {
    root.with_file_name(format!(
        "{}{}",
        root.file_name().unwrap().to_string_lossy(),
        suffix
    ))
}

fn set_user_xattr(path: &Path) -> Result<bool, String> {
    let output = match Command::new("setfattr")
        .args(["-n", "user.nko", "-v", "1"])
        .arg(path)
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("blocked: setfattr unavailable for {}", path.display());
            return Ok(false);
        }
        Err(error) => return Err(format!("run setfattr: {error}")),
    };
    if output.status.success() {
        return Ok(true);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("not supported") || stderr.contains("Operation not supported") {
        eprintln!(
            "blocked: xattr unsupported for {}: {stderr}",
            path.display()
        );
        return Ok(false);
    }
    Err(format!("setfattr failed: {stderr}"))
}

fn clear_user_xattr(path: &Path) {
    let _ = Command::new("setfattr")
        .args(["-x", "user.nko"])
        .arg(path)
        .output();
}

#[test]
fn external_same_size_rewrite_reports_changed_without_write() -> Result<(), String> {
    let fixture = project("same-size", "main.tex", b"AAAA");
    let main = fixture.path("main.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    fs::write(&main, b"BBBB").unwrap();
    assert_eq!(fs::metadata(&main).unwrap().len(), 4);
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", CHANGED)?;
    assert_eq!(fs::read(&main).unwrap(), b"BBBB");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(!present(&app, "id:tex-save-status")?);
    assert!(app.screen().enabled("id:tex-save")?);
    Ok(())
}

#[test]
fn root_swap_to_real_directory_reports_changed_without_write() -> Result<(), String> {
    let fixture = project("root-swap", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let original = fs::read(&main).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    let moved = sibling(&fixture.root, ".moved");
    fs::rename(&fixture.root, &moved).unwrap();
    fs::create_dir(&fixture.root).unwrap();
    fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o700)).unwrap();
    fixture.write(
        "nekooffice.toml",
        b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
    );
    fixture.write("main.tex", &original);
    app.press("id:tex-save")?;
    let result = wait_text(&mut app, "id:tex-save-error", CHANGED);
    let _ = fs::remove_dir_all(&moved);
    result?;
    assert_eq!(fs::read(&main).unwrap(), original);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    Ok(())
}

#[test]
fn deleting_main_or_root_reports_missing() -> Result<(), String> {
    for delete_root in [false, true] {
        let fixture = project(
            if delete_root {
                "delete-root"
            } else {
                "delete-main"
            },
            "main.tex",
            b"body",
        );
        let main = fixture.path("main.tex");
        let original = fs::read(&main).unwrap();
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_edited(&mut app, &fixture)?;
        if delete_root {
            fs::remove_dir_all(&fixture.root).unwrap();
        } else {
            fs::remove_file(&main).unwrap();
        }
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", MISSING)?;
        assert!(!main.exists());
        assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
        assert!(app.screen().enabled("id:tex-save")?);
        if !delete_root {
            assert_eq!(original, b"body");
        }
    }
    Ok(())
}

#[test]
fn symlink_hardlink_and_symlinked_root_report_unsafe() -> Result<(), String> {
    let fixture = project("main-symlink", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let backup = fixture.path("backup.tex");
    fs::write(&backup, b"backup").unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    fs::remove_file(&main).unwrap();
    symlink("backup.tex", &main).unwrap();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", UNSAFE)?;
    assert!(
        fs::symlink_metadata(&main)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&backup).unwrap(), b"backup");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);

    let fixture = project("main-hardlink", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let hard = fixture.path("hard.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    fs::hard_link(&main, &hard).unwrap();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", UNSAFE)?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    fs::remove_file(&hard).unwrap();

    let fixture = project("root-symlink", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    let real = sibling(&fixture.root, ".real");
    fs::rename(&fixture.root, &real).unwrap();
    symlink(&real, &fixture.root).unwrap();
    app.press("id:tex-save")?;
    let result = wait_text(&mut app, "id:tex-save-error", UNSAFE);
    let _ = fs::remove_file(&fixture.root);
    let _ = fs::rename(&real, &fixture.root);
    result?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    Ok(())
}

#[test]
fn writable_mode_before_open_is_unsafe_and_after_open_is_changed() -> Result<(), String> {
    let fixture = project("writable-before", "main.tex", b"body");
    let main = fixture.path("main.tex");
    fs::set_permissions(&main, fs::Permissions::from_mode(0o664)).unwrap();
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", UNSAFE)?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);

    let fixture = project("writable-after", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    fs::set_permissions(&main, fs::Permissions::from_mode(0o664)).unwrap();
    paste_tex(&mut app, "edit")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", CHANGED)?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    Ok(())
}

#[test]
fn xattr_before_open_is_unsafe_and_after_open_is_changed() -> Result<(), String> {
    let fixture = project("xattr-before", "main.tex", b"body");
    let main = fixture.path("main.tex");
    if !set_user_xattr(&main)? {
        return Ok(());
    }
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_edited(&mut app, &fixture)?;
    app.press("id:tex-save")?;
    let result = wait_text(&mut app, "id:tex-save-error", UNSAFE);
    clear_user_xattr(&main);
    result?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);

    let fixture = project("xattr-after", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_project(&mut app, &fixture)?;
    if !set_user_xattr(&main)? {
        return Ok(());
    }
    paste_tex(&mut app, "edit")?;
    app.press("id:tex-save")?;
    let result = wait_text(&mut app, "id:tex-save-error", CHANGED);
    clear_user_xattr(&main);
    result?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    Ok(())
}

#[test]
fn non_root_readonly_parent_reports_permission() -> Result<(), String> {
    if effective_uid() == 0 {
        eprintln!("blocked: euid 0 bypasses parent permission checks");
        return Ok(());
    }
    for mode in [0o500, 0o555] {
        let fixture = project(&format!("readonly-parent-{mode:o}"), "main.tex", b"body");
        let main = fixture.path("main.tex");
        let mut app = start(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
        )?;
        open_edited(&mut app, &fixture)?;
        fs::set_permissions(&fixture.root, fs::Permissions::from_mode(mode)).unwrap();
        app.press("id:tex-save")?;
        let result = wait_text(&mut app, "id:tex-save-error", PERMISSION);
        let _ = fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o700));
        result?;
        assert_eq!(fs::read(&main).unwrap(), b"body");
        assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
        assert!(!present(&app, "id:tex-save-status")?);
        assert!(app.screen().enabled("id:tex-save")?);
    }
    Ok(())
}
