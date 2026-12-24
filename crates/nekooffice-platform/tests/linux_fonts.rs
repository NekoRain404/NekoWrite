#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_fonts::{
    CancelFlag, CatalogFailure, CatalogOutcome, FamilyVerification, FontCatalogPort,
    FontFamilyName, FontSource, Monospace, SystemCatalogRequest,
};
use nekooffice_platform::linux_fonts::LinuxFontCatalog;

static NEXT: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);
impl TempDir {
    fn new(label: &str) -> Self {
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = base.join(format!("font-test-{label}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn u16be(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}
fn u32be(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn table_dir(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| *tag);
    let mut out = Vec::new();
    u32be(&mut out, 0x0001_0000);
    u16be(&mut out, tables.len() as u16);
    u16be(&mut out, 0);
    u16be(&mut out, 0);
    u16be(&mut out, 0);
    let mut data = Vec::new();
    let mut offset = 12 + 16 * tables.len();
    let mut records = Vec::new();
    for (tag, bytes) in &tables {
        while !offset.is_multiple_of(4) {
            data.push(0);
            offset += 1;
        }
        records.extend_from_slice(tag);
        u32be(&mut records, 0);
        u32be(&mut records, offset as u32);
        u32be(&mut records, bytes.len() as u32);
        data.extend_from_slice(bytes);
        offset += bytes.len();
    }
    out.extend_from_slice(&records);
    out.extend_from_slice(&data);
    out
}

fn name_table(family: &str) -> Vec<u8> {
    let strings = [family, &family.replace(' ', "")];
    let mut encoded = Vec::new();
    let mut records = Vec::new();
    for (index, text) in strings.iter().enumerate() {
        let mut utf16 = Vec::new();
        for unit in text.encode_utf16() {
            utf16.extend_from_slice(&unit.to_be_bytes());
        }
        u16be(&mut records, 3);
        u16be(&mut records, 1);
        u16be(&mut records, 0x0409);
        u16be(&mut records, if index == 0 { 1 } else { 6 });
        u16be(&mut records, utf16.len() as u16);
        u16be(&mut records, encoded.len() as u16);
        encoded.extend_from_slice(&utf16);
    }
    let mut out = Vec::new();
    u16be(&mut out, 0);
    u16be(&mut out, strings.len() as u16);
    u16be(&mut out, (6 + 12 * strings.len()) as u16);
    out.extend_from_slice(&records);
    out.extend_from_slice(&encoded);
    out
}

fn os2_table(weight: u16, italic: bool) -> Vec<u8> {
    let mut out = vec![0u8; 78];
    out[0..2].copy_from_slice(&0u16.to_be_bytes());
    out[4..6].copy_from_slice(&weight.to_be_bytes());
    out[6..8].copy_from_slice(&5u16.to_be_bytes());
    if italic {
        out[62..64].copy_from_slice(&1u16.to_be_bytes());
    }
    out
}

fn post_table(mono: bool, italic: bool) -> Vec<u8> {
    let mut out = vec![0u8; 32];
    if italic {
        out[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    }
    if mono {
        out[12..16].copy_from_slice(&1u32.to_be_bytes());
    }
    out
}

fn fixture_font(family: &str, weight: u16, italic: bool, mono: bool) -> Vec<u8> {
    fixture_font_with(family, weight, italic, mono, false)
}
fn fixture_font_with(
    family: &str,
    weight: u16,
    italic: bool,
    mono: bool,
    variable: bool,
) -> Vec<u8> {
    let mut tables = vec![
        (*b"name", name_table(family)),
        (*b"OS/2", os2_table(weight, italic)),
        (*b"post", post_table(mono, italic)),
    ];
    if variable {
        tables.push((*b"fvar", vec![0u8; 16]));
    }
    table_dir(tables)
}

fn write_font(dir: &Path, name: &str, family: &str, weight: u16, italic: bool, mono: bool) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), fixture_font(family, weight, italic, mono)).unwrap();
}
fn write_config(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, format!("<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n<fontconfig>\n{body}\n</fontconfig>\n")).unwrap();
}
fn scan(config: &Path) -> CatalogOutcome {
    let port = LinuxFontCatalog::with_config(config.to_path_buf());
    port.scan(
        &SystemCatalogRequest {
            explicit_refresh: false,
        },
        &CancelFlag::new(),
    )
}
fn complete(outcome: CatalogOutcome) -> nekooffice_fonts::SystemCatalog {
    match outcome {
        CatalogOutcome::Complete(catalog) => catalog,
        other => panic!("expected complete, got {other:?}"),
    }
}
fn fam(name: &str) -> FontFamilyName {
    FontFamilyName::parse(name).unwrap()
}

#[test]
fn fixture_fonts_are_parsed_with_variants_and_monospace() {
    let tmp = TempDir::new("scan");
    let fonts = tmp.path().join("fonts");
    write_font(&fonts, "regular.ttf", "Fixture Sans", 400, false, false);
    write_font(&fonts, "bold.ttf", "Fixture Sans", 700, false, false);
    write_font(&fonts, "italic.ttf", "Fixture Sans", 400, true, false);
    write_font(&fonts, "mono.ttf", "Fixture Mono", 400, false, true);
    let config = tmp.path().join("fonts.conf");
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    let catalog = complete(scan(&config));
    assert_eq!(catalog.skipped_files, 0);
    assert_eq!(catalog.catalog.families().count(), 2);
    let sans = catalog.catalog.family(&fam("Fixture Sans")).unwrap();
    assert_eq!(sans.variants.len(), 3);
    assert!(sans.variants.iter().any(|v| v.weight == 700));
    assert!(sans.variants.iter().any(|v| v.italic));
    assert_eq!(sans.monospace, Monospace::Proportional);
    assert_eq!(
        catalog
            .catalog
            .family(&fam("Fixture Mono"))
            .unwrap()
            .monospace,
        Monospace::Monospaced
    );
}

#[test]
fn variable_font_table_flag_is_preserved() {
    let tmp = TempDir::new("variable");
    let fonts = tmp.path().join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::write(
        fonts.join("var.ttf"),
        fixture_font_with("Fixture Variable", 400, false, false, true),
    )
    .unwrap();
    let config = tmp.path().join("fonts.conf");
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    let catalog = complete(scan(&config));
    assert!(
        catalog
            .catalog
            .family(&fam("Fixture Variable"))
            .unwrap()
            .variants[0]
            .variable
    );
}

#[test]
fn empty_and_missing_directories_are_successful_and_bad_fonts_are_skipped() {
    let tmp = TempDir::new("empty");
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let missing = tmp.path().join("missing");
    let config = tmp.path().join("fonts.conf");
    write_config(
        &config,
        &format!(
            "<dir>{}</dir><dir>{}</dir>",
            empty.display(),
            missing.display()
        ),
    );
    let catalog = complete(scan(&config));
    assert!(catalog.catalog.is_empty());
    assert_eq!(catalog.skipped_files, 0);

    let fonts = tmp.path().join("mixed");
    write_font(&fonts, "good.ttf", "Good", 400, false, false);
    std::fs::write(fonts.join("bad.ttf"), b"not a font").unwrap();
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    let catalog = complete(scan(&config));
    assert_eq!(catalog.catalog.families().count(), 1);
    assert_eq!(catalog.skipped_files, 1);

    std::fs::write(fonts.join("bad2.otf"), b"also bad").unwrap();
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    let catalog = complete(scan(&config));
    assert_eq!(catalog.skipped_files, 2);
}

#[test]
fn config_failures_are_explicit_and_include_relative_ignore_missing_and_cycle() {
    let tmp = TempDir::new("config");
    let missing = tmp.path().join("none/fonts.conf");
    assert_eq!(
        scan(&missing),
        CatalogOutcome::Failed(CatalogFailure::ConfigMissing)
    );

    let syntax = tmp.path().join("syntax.conf");
    write_config(&syntax, "<dir>");
    assert_eq!(
        scan(&syntax),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let reset = tmp.path().join("reset.conf");
    write_config(&reset, "<reset-dirs/>");
    assert_eq!(
        scan(&reset),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let missing_include = tmp.path().join("missing-include.conf");
    write_config(
        &missing_include,
        &format!(
            "<include>{}</include>",
            tmp.path().join("nope.conf").display()
        ),
    );
    assert_eq!(
        scan(&missing_include),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );
    let missing_dir_include = tmp.path().join("missing-dir-include.conf");
    write_config(
        &missing_dir_include,
        &format!(
            "<include>{}</include>",
            tmp.path().join("missing-conf.d").display()
        ),
    );
    assert_eq!(
        scan(&missing_dir_include),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );
    let ignored = tmp.path().join("ignored.conf");
    write_config(
        &ignored,
        &format!(
            "<include ignore_missing=\"yes\">{}</include>",
            tmp.path().join("conf.d").display()
        ),
    );
    assert!(matches!(scan(&ignored), CatalogOutcome::Complete(_)));

    let child = tmp.path().join("conf.d/child.conf");
    write_config(&child, "");
    let included = tmp.path().join("included.conf");
    write_config(
        &included,
        "<include prefix=\"relative\">conf.d/child.conf</include>",
    );
    assert!(matches!(scan(&included), CatalogOutcome::Complete(_)));

    let a = tmp.path().join("a.conf");
    let b = tmp.path().join("b.conf");
    write_config(&a, "<include prefix=\"relative\">b.conf</include>");
    write_config(&b, "<include prefix=\"relative\">a.conf</include>");
    assert_eq!(
        scan(&a),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let bad_child = tmp.path().join("conf.d/bad.conf");
    write_config(&bad_child, "<dir>");
    let include_bad = tmp.path().join("include-bad.conf");
    write_config(
        &include_bad,
        "<include prefix=\"relative\">conf.d/bad.conf</include>",
    );
    assert_eq!(
        scan(&include_bad),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let not_dir = tmp.path().join("file-not-dir");
    std::fs::write(&not_dir, b"x").unwrap();
    let bad_dir = tmp.path().join("bad-dir.conf");
    write_config(&bad_dir, &format!("<dir>{}</dir>", not_dir.display()));
    assert_eq!(
        scan(&bad_dir),
        CatalogOutcome::Failed(CatalogFailure::DirectoryUnreadable)
    );
}

#[test]
fn include_depth_and_oversize_font_limits_fail_whole_scan() {
    let tmp = TempDir::new("limits");
    let mut previous = tmp.path().join("depth0.conf");
    write_config(&previous, "");
    for depth in 1..=10 {
        let next = tmp.path().join(format!("depth{depth}.conf"));
        let name = previous.file_name().unwrap().to_str().unwrap();
        write_config(
            &next,
            &format!("<include prefix=\"relative\">{name}</include>"),
        );
        previous = next;
    }
    assert_eq!(
        scan(&previous),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let fonts = tmp.path().join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let big = std::fs::File::create(fonts.join("big.ttf")).unwrap();
    big.set_len(64 * 1024 * 1024 + 1).unwrap();
    let config = tmp.path().join("big.conf");
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    assert_eq!(
        scan(&config),
        CatalogOutcome::Failed(CatalogFailure::LimitExceeded)
    );
}

#[test]
fn verify_family_checks_current_file_and_cancel_is_observed() {
    let tmp = TempDir::new("verify");
    let fonts = tmp.path().join("fonts");
    write_font(&fonts, "good.ttf", "Verified Family", 400, false, false);
    let config = tmp.path().join("fonts.conf");
    write_config(&config, &format!("<dir>{}</dir>", fonts.display()));
    let port = LinuxFontCatalog::with_config(config);
    let cancel = CancelFlag::new();
    assert!(matches!(
        port.scan(&SystemCatalogRequest::default(), &cancel),
        CatalogOutcome::Complete(_)
    ));
    assert_eq!(
        port.verify_family(FontSource::System, &fam("Verified Family"), &cancel),
        FamilyVerification::Verified
    );
    assert_eq!(
        port.verify_family(FontSource::System, &fam("Missing"), &cancel),
        FamilyVerification::Missing
    );
    assert_eq!(
        port.verify_family(FontSource::Bundled, &fam("Verified Family"), &cancel),
        FamilyVerification::Unavailable
    );
    let cancelled = CancelFlag::new();
    cancelled.cancel();
    assert_eq!(
        port.verify_family(FontSource::System, &fam("Verified Family"), &cancelled),
        FamilyVerification::Cancelled
    );
    std::fs::remove_file(fonts.join("good.ttf")).unwrap();
    assert_eq!(
        port.verify_family(FontSource::System, &fam("Verified Family"), &cancel),
        FamilyVerification::Missing
    );
}

#[test]
#[ignore]
fn cancelled_and_environment_config_helper() {
    let cancel = CancelFlag::new();
    cancel.cancel();
    let port = LinuxFontCatalog::with_config(PathBuf::from("/definitely/missing/fonts.conf"));
    assert_eq!(
        port.scan(&SystemCatalogRequest::default(), &cancel),
        CatalogOutcome::Cancelled
    );

    if let Ok(_root) = std::env::var("NKO_FONT_ENV_ROOT") {
        let outcome = LinuxFontCatalog::environment()
            .scan(&SystemCatalogRequest::default(), &CancelFlag::new());
        let catalog = complete(outcome);
        assert!(catalog.catalog.contains(&fam("Xdg Font")));
        assert!(catalog.catalog.contains(&fam("Home Font")));
    }
}

#[test]
fn production_environment_paths_are_read_through_library_calculation_without_env_mutation() {
    let tmp = TempDir::new("env");
    let xdg = tmp.path().join("xdg");
    let home = tmp.path().join("home");
    let xdg_fonts = tmp.path().join("xdg-fonts");
    let home_fonts = home.join(".fonts");
    write_font(&xdg_fonts, "xdg.ttf", "Xdg Font", 400, false, false);
    write_font(&home_fonts, "home.ttf", "Home Font", 400, false, false);
    write_config(
        &xdg.join("fontconfig/fonts.conf"),
        &format!("<dir>{}</dir>", xdg_fonts.display()),
    );
    let root = tmp.path().join("root.conf");
    write_config(
        &root,
        "<include prefix=\"xdg\">fontconfig/fonts.conf</include><dir>~/.fonts</dir>",
    );
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("cancelled_and_environment_config_helper")
        .arg("--ignored")
        .arg("--nocapture")
        .env("NKO_FONT_ENV_ROOT", tmp.path())
        .env("FONTCONFIG_FILE", &root)
        .env("XDG_CONFIG_HOME", &xdg)
        .env("HOME", &home)
        .env("XDG_DATA_HOME", tmp.path().join("data"))
        .status()
        .unwrap();
    assert!(status.success(), "child environment probe failed");
}

#[test]
#[ignore]
fn standard_fontconfig_fixture_child() {
    let Ok(expect) = std::env::var("NKO_FONT_STANDARD_EXPECT") else {
        return;
    };
    let outcome =
        LinuxFontCatalog::environment().scan(&SystemCatalogRequest::default(), &CancelFlag::new());
    match expect.as_str() {
        "families" => {
            let catalog = complete(outcome);
            assert!(catalog.catalog.contains(&fam("Xdg Font")));
            assert!(catalog.catalog.contains(&fam("Home Font")));
            assert!(catalog.catalog.contains(&fam("Conf Font")));
        }
        "without-conf" => {
            let catalog = complete(outcome);
            assert!(catalog.catalog.contains(&fam("Xdg Font")));
            assert!(catalog.catalog.contains(&fam("Home Font")));
            assert!(!catalog.catalog.contains(&fam("Conf Font")));
        }
        "bad" => assert_eq!(
            outcome,
            CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
        ),
        "unreadable" => assert_eq!(
            outcome,
            CatalogOutcome::Failed(CatalogFailure::ConfigUnreadable)
        ),
        "cycle" => assert_eq!(
            outcome,
            CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
        ),
        other => panic!("unknown expectation {other}"),
    }
}

fn run_standard_child(root: &Path, expect: &str) {
    let etc = root.join("etc-fontconfig");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("standard_fontconfig_fixture_child")
        .arg("--ignored")
        .arg("--nocapture")
        .env("NKO_FONT_STANDARD_EXPECT", expect)
        .env("FONTCONFIG_FILE", etc.join("fonts.conf"))
        .env("FONTCONFIG_PATH", &etc)
        .env("XDG_CONFIG_HOME", root.join("xdg-config"))
        .env("XDG_DATA_HOME", root.join("xdg-data"))
        .env("HOME", root.join("home"))
        .status()
        .unwrap();
    assert!(status.success(), "child expectation {expect} failed");
}

#[test]
fn standard_config_copy_include_directory_isolated_from_host() {
    let tmp = TempDir::new("standard");
    let etc = tmp.path().join("etc-fontconfig");
    let xdg_fonts = tmp.path().join("xdg-data/fonts");
    let home_fonts = tmp.path().join("home/.fonts");
    let local_fonts = tmp.path().join("local-fonts");
    write_font(&xdg_fonts, "x.ttf", "Xdg Font", 400, false, false);
    write_font(&home_fonts, "h.ttf", "Home Font", 400, false, false);
    write_font(&local_fonts, "c.ttf", "Conf Font", 400, false, false);
    write_config(
        &etc.join("fonts.conf"),
        "<dir prefix=\"xdg\">fonts</dir><dir>~/.fonts</dir><include ignore_missing=\"yes\">conf.d</include>",
    );
    let conf_d = etc.join("conf.d");
    std::fs::create_dir_all(&conf_d).unwrap();
    std::fs::write(
        conf_d.join("50-local.conf"),
        format!(
            "<fontconfig><dir>{}</dir></fontconfig>",
            local_fonts.display()
        ),
    )
    .unwrap();

    run_standard_child(tmp.path(), "families");

    // Missing include directory is ignored only because ignore_missing=yes.
    std::fs::remove_dir_all(&conf_d).unwrap();
    run_standard_child(tmp.path(), "without-conf");

    std::fs::create_dir_all(&conf_d).unwrap();
    std::fs::write(conf_d.join("10-bad.conf"), "<fontconfig><dir>").unwrap();
    run_standard_child(tmp.path(), "bad");

    std::fs::remove_file(conf_d.join("10-bad.conf")).unwrap();
    let unreadable = conf_d.join("20-unreadable.conf");
    std::fs::write(&unreadable, "<fontconfig></fontconfig>").unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&unreadable).unwrap().permissions().mode();
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
    let root_can_read = std::fs::File::open(&unreadable).is_ok();
    if !root_can_read {
        run_standard_child(tmp.path(), "unreadable");
    }
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(mode)).unwrap();
    std::fs::remove_file(&unreadable).unwrap();
    let loop_link = conf_d.join("20-loop.conf");
    std::os::unix::fs::symlink("20-loop.conf", &loop_link).unwrap();
    run_standard_child(tmp.path(), "unreadable");
    std::fs::remove_file(&loop_link).unwrap();

    std::fs::write(
        conf_d.join("30-cycle.conf"),
        "<fontconfig><include prefix=\"relative\">../conf.d</include></fontconfig>",
    )
    .unwrap();
    run_standard_child(tmp.path(), "cycle");
}

#[test]
fn config_bytes_total_font_bytes_and_entry_bounds_reject_whole_scan() {
    let tmp = TempDir::new("bounds");
    let huge_config = tmp.path().join("huge.conf");
    std::fs::write(
        &huge_config,
        format!("<fontconfig>{}</fontconfig>", " ".repeat(1024 * 1024 + 1)),
    )
    .unwrap();
    assert_eq!(
        scan(&huge_config),
        CatalogOutcome::Failed(CatalogFailure::ConfigInvalid)
    );

    let fonts = tmp.path().join("many-bytes");
    std::fs::create_dir_all(&fonts).unwrap();
    for index in 0..9 {
        let file = std::fs::File::create(fonts.join(format!("f{index}.ttf"))).unwrap();
        file.set_len(60 * 1024 * 1024).unwrap();
    }
    let over_total = tmp.path().join("over-total.conf");
    write_config(&over_total, &format!("<dir>{}</dir>", fonts.display()));
    assert_eq!(
        scan(&over_total),
        CatalogOutcome::Failed(CatalogFailure::LimitExceeded)
    );

    let entries = tmp.path().join("many-entries");
    std::fs::create_dir_all(&entries).unwrap();
    for index in 0..10_001 {
        std::fs::write(entries.join(format!("e{index}.txt")), b"").unwrap();
    }
    let over_entries = tmp.path().join("over-entries.conf");
    write_config(&over_entries, &format!("<dir>{}</dir>", entries.display()));
    assert_eq!(
        scan(&over_entries),
        CatalogOutcome::Failed(CatalogFailure::LimitExceeded)
    );
}
