use nekooffice_tex::{
    ProjectConfigError, ProjectProvider, ProjectRelativePath, ProjectRelativePathError,
    parse_project_config,
};

fn parse(text: &str) -> Result<nekooffice_tex::ProjectConfig, ProjectConfigError> {
    parse_project_config(text.as_bytes())
}

#[test]
fn minimal_and_full_schema_one_parse() {
    let config = parse(
        r#"
schema = 1
main = "main.tex"
provider = "embedded-tectonic"
shell_escape = false
output = "build/main.pdf"
"#,
    )
    .expect("valid config");
    assert_eq!(config.main().as_str(), "main.tex");
    assert_eq!(config.provider(), ProjectProvider::EmbeddedTectonic);
    assert!(!config.shell_escape());
    assert_eq!(config.output().unwrap().as_str(), "build/main.pdf");

    let no_shell =
        parse("schema = 1\nmain = \"chapters/Main.TEX\"\nprovider = \"system-latexmk\"\n")
            .expect("default shell_escape");
    assert!(!no_shell.shell_escape());
    assert_eq!(no_shell.provider(), ProjectProvider::SystemLatexmk);
    assert!(no_shell.output().is_none());

    let system = parse("schema = 1\nmain = \"a.tex\"\nprovider = \"system-tectonic\"\n").unwrap();
    assert_eq!(system.provider(), ProjectProvider::SystemTectonic);
}

#[test]
fn schema_future_and_invalid_are_distinct() {
    let base = "main = \"main.tex\"\nprovider = \"embedded-tectonic\"\n";
    assert_eq!(
        parse(&format!("schema = 2\n{base}")).unwrap_err(),
        ProjectConfigError::UnsupportedSchema
    );
    assert_eq!(
        parse(&format!("schema = 2\nunknown = 1\n{base}")).unwrap_err(),
        ProjectConfigError::UnsupportedSchema
    );
    for schema in [
        "schema = 0",
        "schema = -1",
        "schema = 1.0",
        "schema = \"1\"",
    ] {
        assert_eq!(
            parse(&format!("{schema}\n{base}")).unwrap_err(),
            ProjectConfigError::InvalidSchema,
            "{schema}"
        );
    }
    assert_eq!(parse(base).unwrap_err(), ProjectConfigError::MissingKey);
}

#[test]
fn unknown_keys_and_types_are_rejected() {
    let base = "schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n";
    assert_eq!(
        parse(&format!("{base}extra = true\n")).unwrap_err(),
        ProjectConfigError::UnknownKey
    );
    assert_eq!(
        parse(&format!("{base}[section]\nx = 1\n")).unwrap_err(),
        ProjectConfigError::UnknownKey
    );
    assert_eq!(
        parse("schema = 1\nmain = \"main.tex\"\n").unwrap_err(),
        ProjectConfigError::MissingKey
    );
    assert_eq!(
        parse("schema = 1\nprovider = \"embedded-tectonic\"\n").unwrap_err(),
        ProjectConfigError::MissingKey
    );
    for provider in ["auto", "EMBEDDED-TECTONIC", "tectonic", ""] {
        assert_eq!(
            parse(&format!(
                "schema = 1\nmain = \"main.tex\"\nprovider = \"{provider}\"\n"
            ))
            .unwrap_err(),
            ProjectConfigError::InvalidProvider,
            "{provider}"
        );
    }
    assert_eq!(
        parse("schema = 1\nmain = \"main.tex\"\nprovider = 1\n").unwrap_err(),
        ProjectConfigError::InvalidProvider
    );
}

#[test]
fn shell_escape_only_false_is_accepted() {
    let base = "schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n";
    assert_eq!(
        parse(&format!("{base}shell_escape = true\n")).unwrap_err(),
        ProjectConfigError::ShellEscapeForbidden
    );
    assert_eq!(
        parse(&format!("{base}shell_escape = \"false\"\n")).unwrap_err(),
        ProjectConfigError::InvalidShellEscape
    );
    assert!(
        !parse(&format!("{base}shell_escape = false\n"))
            .unwrap()
            .shell_escape()
    );
}

#[test]
fn main_and_output_paths_are_relative_tex_safe() {
    let base = "schema = 1\nprovider = \"embedded-tectonic\"\n";
    for (main, error) in [
        ("\"/abs.tex\"", ProjectConfigError::InvalidMain),
        ("\"../escape.tex\"", ProjectConfigError::InvalidMain),
        ("\"a//b.tex\"", ProjectConfigError::InvalidMain),
        ("\"a/./b.tex\"", ProjectConfigError::InvalidMain),
        ("\"main.latex\"", ProjectConfigError::InvalidMain),
        ("\"main.txt\"", ProjectConfigError::InvalidMain),
        ("\".tex\"", ProjectConfigError::InvalidMain),
        ("1", ProjectConfigError::InvalidMain),
    ] {
        assert_eq!(
            parse(&format!("{base}main = {main}\n")).unwrap_err(),
            error,
            "{main}"
        );
    }
    for output in ["\"/abs.pdf\"", "\"../out.pdf\"", "1"] {
        assert_eq!(
            parse(&format!("{base}main = \"main.tex\"\noutput = {output}\n")).unwrap_err(),
            ProjectConfigError::InvalidOutput,
            "{output}"
        );
    }
    let nested =
        parse("schema = 1\nmain = \"chapters/ch1.tex\"\nprovider = \"embedded-tectonic\"\n")
            .unwrap();
    assert_eq!(
        nested.main().segments(),
        &["chapters".to_owned(), "ch1.tex".to_owned()]
    );
}

#[test]
fn syntax_utf8_bom_nul_and_size_are_rejected() {
    assert_eq!(
        parse("schema = 1\nmain = \"main.tex\n").unwrap_err(),
        ProjectConfigError::InvalidToml
    );
    assert_eq!(
        parse("schema = 1\nschema = 1\n").unwrap_err(),
        ProjectConfigError::InvalidToml
    );
    assert_eq!(
        parse_project_config(b"\xFF\xFE").unwrap_err(),
        ProjectConfigError::InvalidUtf8
    );
    assert_eq!(
        parse_project_config(b"schema = 1\0\n").unwrap_err(),
        ProjectConfigError::InvalidUtf8
    );
    assert_eq!(
        parse("\u{feff}schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n")
            .unwrap_err(),
        ProjectConfigError::InvalidToml
    );
    let too_large = format!(
        "schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n#{}",
        "a".repeat(65_536)
    );
    assert_eq!(parse(&too_large).unwrap_err(), ProjectConfigError::TooLarge);
}

#[test]
fn paths_and_debug_are_length_only() {
    assert!(ProjectRelativePath::new_tex("main.latex").is_err());
    assert_eq!(
        ProjectRelativePath::new_tex("main.latex"),
        Err(ProjectRelativePathError::NotTex)
    );
    let path = ProjectRelativePath::new_tex("secret-dir/main.tex").unwrap();
    let debug = format!("{path:?}");
    assert!(!debug.contains("secret"));
    assert!(debug.contains("len="));
    let config =
        parse("schema = 1\nmain = \"secret-dir/main.tex\"\nprovider = \"embedded-tectonic\"\n")
            .unwrap();
    let debug = format!("{config:?}");
    assert!(!debug.contains("secret"));
}
