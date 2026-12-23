#![cfg(target_os = "linux")]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

#[test]
fn manifest_exposes_only_the_canonical_nekooffice_binary() -> Result<(), String> {
    let manifest = std::env::current_dir()
        .map_err(|error| format!("resolve app test directory: {error}"))?
        .join("Cargo.toml");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--no-deps",
            "--locked",
            "--offline",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .map_err(|error| format!("run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed ({})\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("parse cargo metadata: {error}"))?;

    let packages = metadata["packages"]
        .as_array()
        .ok_or("metadata has no packages array")?;
    let package = packages
        .iter()
        .find(|package| package["name"] == "nekooffice-app")
        .ok_or("metadata has no nekooffice-app package")?;
    assert_eq!(package["name"], "nekooffice-app");

    let targets = package["targets"]
        .as_array()
        .ok_or("nekooffice-app has no targets array")?;
    let bins: Vec<&Value> = targets
        .iter()
        .filter(|target| {
            target["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
        })
        .collect();
    assert_eq!(bins.len(), 1, "expected exactly one binary target");

    let bin_name = bins[0]["name"]
        .as_str()
        .ok_or("binary target has no name")?;
    assert_eq!(bin_name, "nekooffice");
    assert!(!bins.iter().any(|target| target["name"] == "nekooffice-app"));

    let src_path = bins[0]["src_path"]
        .as_str()
        .ok_or("binary target has no src_path")?;
    let actual_src = fs::canonicalize(src_path)
        .map_err(|error| format!("canonicalize bin src_path {src_path:?}: {error}"))?;
    let expected_src = manifest
        .parent()
        .ok_or_else(|| format!("manifest has no parent: {manifest:?}"))?
        .join("src/main.rs");
    let expected_src = fs::canonicalize(&expected_src)
        .map_err(|error| format!("canonicalize expected src {expected_src:?}: {error}"))?;
    assert_eq!(
        actual_src, expected_src,
        "bin src_path must resolve to apps/nekooffice/src/main.rs"
    );
    assert!(Path::new(src_path).ends_with("src/main.rs"));
    Ok(())
}
