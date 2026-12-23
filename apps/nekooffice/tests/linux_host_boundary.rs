//! NKO-100 boundary regression: the app manifest must depend on the Linux
//! native host seam (`nekooffice-platform`) for its Linux target and must stop
//! depending on the backend (`nsh-platform-linux`) directly. The assertions
//! read Cargo's own metadata (`--no-deps --locked --offline`), not source text.

#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const LINUX_TARGET: &str = "cfg(target_os = \"linux\")";

fn repo_relative(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn app_dependencies(metadata: &Value) -> Result<&[Value], String> {
    let packages = metadata["packages"]
        .as_array()
        .ok_or("metadata has no packages array")?;
    let app = packages
        .iter()
        .find(|package| package["name"] == "nekooffice-app")
        .ok_or("metadata has no nekooffice-app package")?;
    app["dependencies"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "nekooffice-app has no dependencies array".to_owned())
}

#[test]
fn linux_target_uses_platform_host_seam_and_not_the_backend_directly() -> Result<(), String> {
    let manifest = repo_relative("Cargo.toml");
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
    let dependencies = app_dependencies(&metadata)?;

    let platform = dependencies
        .iter()
        .find(|dependency| {
            dependency["name"] == "nekooffice-platform"
                && dependency["kind"].is_null()
                && dependency["target"] == LINUX_TARGET
        })
        .ok_or("nekooffice-app is missing its Linux-target nekooffice-platform dependency")?;
    let expected_path = repo_relative("../../crates/nekooffice-platform")
        .canonicalize()
        .map_err(|error| format!("canonicalize expected platform path: {error}"))?;
    let declared_path = platform["path"]
        .as_str()
        .ok_or("nekooffice-platform dependency has no path")?;
    let actual_path = Path::new(declared_path)
        .canonicalize()
        .map_err(|error| format!("canonicalize declared platform path: {error}"))?;
    if actual_path != expected_path {
        return Err(format!(
            "nekooffice-platform path is {actual_path:?}, expected {expected_path:?}"
        ));
    }
    if !platform["source"].is_null() || platform["req"] != "*" {
        return Err(format!(
            "nekooffice-platform must be a plain path dependency: {platform}"
        ));
    }

    if dependencies
        .iter()
        .any(|dependency| dependency["name"] == "nsh-platform-linux")
    {
        return Err(
            "nekooffice-app still depends on nsh-platform-linux directly; the native host seam must own it"
                .to_owned(),
        );
    }
    Ok(())
}
