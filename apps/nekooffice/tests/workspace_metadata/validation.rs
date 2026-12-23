use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn validate_metadata(
    metadata: &serde_json::Value,
    label: &str,
    expected_root: &Path,
    expected_target: &Path,
    expected_manifests: &[PathBuf],
) -> Result<(), String> {
    let actual_root_text = metadata
        .get("workspace_root")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("{label}: missing workspace_root"))?;
    let actual_root = fs::canonicalize(actual_root_text).map_err(|error| {
        format!("{label}: canonicalize workspace_root {actual_root_text:?}: {error}")
    })?;
    if actual_root != expected_root {
        return Err(format!(
            "{label}: workspace_root {actual_root:?} != expected {expected_root:?}"
        ));
    }
    let actual_target_text = metadata
        .get("target_directory")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("{label}: missing target_directory"))?;
    let actual_target = fs::canonicalize(actual_target_text).map_err(|error| {
        format!("{label}: canonicalize target_directory {actual_target_text:?}: {error}")
    })?;
    if actual_target != expected_target {
        return Err(format!(
            "{label}: target_directory {actual_target:?} != expected {expected_target:?}"
        ));
    }
    let members = metadata
        .get("workspace_members")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{label}: missing workspace_members"))?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{label}: missing packages"))?;
    // Cargo member IDs are opaque path+file IDs whose paths are percent-encoded;
    // resolve each exact ID to one package before canonicalizing its manifest.
    let mut seen_member_ids = HashSet::new();
    let mut member_manifests = Vec::with_capacity(members.len());
    for member in members {
        let member_id = member
            .as_str()
            .ok_or_else(|| format!("{label}: workspace member ID is not a string"))?;
        if !seen_member_ids.insert(member_id) {
            return Err(format!(
                "{label}: duplicate workspace member ID {member_id:?}"
            ));
        }
        let mut matched = packages.iter().filter(|package| {
            package.get("id").and_then(serde_json::Value::as_str) == Some(member_id)
        });
        let package = matched.next().ok_or_else(|| {
            format!("{label}: workspace member ID {member_id:?} has no matching package")
        })?;
        if matched.next().is_some() {
            return Err(format!(
                "{label}: workspace member ID {member_id:?} matches multiple packages"
            ));
        }
        let manifest_text = package
            .get("manifest_path")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("{label}: member {member_id:?} has no manifest_path"))?;
        let manifest_path = fs::canonicalize(manifest_text).map_err(|error| {
            format!("{label}: canonicalize manifest_path {manifest_text:?}: {error}")
        })?;
        // Path::starts_with compares components, so a sibling like `root-sibling`
        // cannot pass by sharing a string prefix with the expected root.
        if !manifest_path.starts_with(expected_root) {
            return Err(format!(
                "{label}: member {member_id:?} manifest {manifest_path:?} is outside expected workspace root {expected_root:?}"
            ));
        }
        member_manifests.push(manifest_path);
    }
    let mut expected_sorted = expected_manifests.to_vec();
    expected_sorted.sort();
    member_manifests.sort();
    if member_manifests != expected_sorted {
        return Err(format!(
            "{label}: workspace member manifests {member_manifests:?} != expected {expected_sorted:?}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_metadata;
    use crate::fixture::{Fixture, SPECIAL_WORKSPACE_REL, with_fixture};
    use std::fs;
    use std::path::{Path, PathBuf};

    struct ValidMetadata {
        metadata: serde_json::Value,
        root: PathBuf,
        target: PathBuf,
        manifest: PathBuf,
    }

    fn path_text(path: &Path) -> Result<String, String> {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("fixture path is not UTF-8: {path:?}"))
    }

    fn valid_metadata(fixture: &Fixture) -> Result<ValidMetadata, String> {
        let (workspace, manifest) = fixture.create_special_character_workspace()?;
        let root = fs::canonicalize(&workspace)
            .map_err(|error| format!("canonicalize fixture workspace: {error}"))?;
        let target = fs::canonicalize(fixture.target())
            .map_err(|error| format!("canonicalize fixture target: {error}"))?;
        let manifest = fs::canonicalize(&manifest)
            .map_err(|error| format!("canonicalize fixture manifest: {error}"))?;
        let opaque_member = "path+file:///opaque/encoded%20path#nko100_fixture@0.1.0";
        let metadata = serde_json::json!({
            "workspace_root": path_text(&root)?,
            "target_directory": path_text(&target)?,
            "workspace_members": [opaque_member],
            "packages": [{
                "id": opaque_member,
                "manifest_path": path_text(&manifest)?,
            }],
        });
        Ok(ValidMetadata {
            metadata,
            root,
            target,
            manifest,
        })
    }

    fn expect_validation_error(
        metadata: &serde_json::Value,
        expected_root: &Path,
        expected_target: &Path,
        expected_manifests: &[PathBuf],
        label: &str,
    ) -> Result<String, String> {
        match validate_metadata(
            metadata,
            "synthetic",
            expected_root,
            expected_target,
            expected_manifests,
        ) {
            Ok(()) => Err(format!("{label} must be rejected")),
            Err(error) => Ok(error),
        }
    }

    #[test]
    fn validates_opaque_id_and_special_character_paths() -> Result<(), String> {
        with_fixture("validator 中文 \"quote\" \\backslash", |fixture| {
            let valid = valid_metadata(fixture)?;
            validate_metadata(
                &valid.metadata,
                "special",
                &valid.root,
                &valid.target,
                std::slice::from_ref(&valid.manifest),
            )
        })
    }

    #[test]
    fn rejects_unknown_duplicate_and_conflicting_ids() -> Result<(), String> {
        with_fixture("validator-ids", |fixture| {
            let valid = valid_metadata(fixture)?;
            let expected = std::slice::from_ref(&valid.manifest);

            let mut unknown = valid.metadata.clone();
            unknown["workspace_members"] =
                serde_json::json!(["path+file:///opaque/encoded%20path#unknown"]);
            let error =
                expect_validation_error(&unknown, &valid.root, &valid.target, expected, "unknown")?;
            if !error.contains("no matching package") {
                return Err(format!("unexpected unknown-member error: {error}"));
            }

            let mut duplicate_member = valid.metadata.clone();
            let member = duplicate_member["workspace_members"][0].clone();
            duplicate_member["workspace_members"] = serde_json::json!([member, member]);
            let error = expect_validation_error(
                &duplicate_member,
                &valid.root,
                &valid.target,
                expected,
                "duplicate member",
            )?;
            if !error.contains("duplicate workspace member ID") {
                return Err(format!("unexpected duplicate-member error: {error}"));
            }

            let mut duplicate_package = valid.metadata.clone();
            let package = duplicate_package["packages"][0].clone();
            duplicate_package["packages"] = serde_json::json!([package, package]);
            let error = expect_validation_error(
                &duplicate_package,
                &valid.root,
                &valid.target,
                expected,
                "multi-match package",
            )?;
            if !error.contains("matches multiple packages") {
                return Err(format!("unexpected multi-match error: {error}"));
            }
            Ok(())
        })
    }

    #[test]
    fn rejects_wrong_root_and_wrong_target() -> Result<(), String> {
        with_fixture("validator-root-target", |fixture| {
            let valid = valid_metadata(fixture)?;
            let expected = std::slice::from_ref(&valid.manifest);

            let other_root = fs::canonicalize(fixture.create_dir("other-root")?)
                .map_err(|error| format!("canonicalize other root: {error}"))?;
            let mut wrong_root = valid.metadata.clone();
            wrong_root["workspace_root"] = serde_json::json!(path_text(&other_root)?);
            let error =
                expect_validation_error(&wrong_root, &valid.root, &valid.target, expected, "root")?;
            if !error.contains("workspace_root") {
                return Err(format!("unexpected wrong-root error: {error}"));
            }

            let other_target = fs::canonicalize(fixture.create_dir("other-target")?)
                .map_err(|error| format!("canonicalize other target: {error}"))?;
            let mut wrong_target = valid.metadata.clone();
            wrong_target["target_directory"] = serde_json::json!(path_text(&other_target)?);
            let error = expect_validation_error(
                &wrong_target,
                &valid.root,
                &valid.target,
                expected,
                "target",
            )?;
            if !error.contains("target_directory") {
                return Err(format!("unexpected wrong-target error: {error}"));
            }
            Ok(())
        })
    }

    #[test]
    fn rejects_sibling_prefix_and_wrong_member_counts() -> Result<(), String> {
        with_fixture("validator-members", |fixture| {
            let valid = valid_metadata(fixture)?;
            let sibling_rel = format!("{SPECIAL_WORKSPACE_REL}-sibling");
            let sibling_manifest = fixture.write_new_file(
                Path::new(&sibling_rel).join("Cargo.toml"),
                "[package]\nname = \"sibling\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            )?;
            let sibling_manifest = fs::canonicalize(sibling_manifest)
                .map_err(|error| format!("canonicalize sibling manifest: {error}"))?;

            let mut outside = valid.metadata.clone();
            outside["packages"][0]["manifest_path"] =
                serde_json::json!(path_text(&sibling_manifest)?);
            let error = expect_validation_error(
                &outside,
                &valid.root,
                &valid.target,
                std::slice::from_ref(&valid.manifest),
                "sibling prefix",
            )?;
            if !error.contains("outside expected workspace root") {
                return Err(format!("unexpected sibling-prefix error: {error}"));
            }

            let too_many = vec![valid.manifest.clone(), sibling_manifest.clone()];
            let error = expect_validation_error(
                &valid.metadata,
                &valid.root,
                &valid.target,
                &too_many,
                "extra expected member",
            )?;
            if !error.contains("workspace member manifests") {
                return Err(format!("unexpected extra-member error: {error}"));
            }

            let error = expect_validation_error(
                &valid.metadata,
                &valid.root,
                &valid.target,
                &[],
                "missing expected member",
            )?;
            if !error.contains("workspace member manifests") {
                return Err(format!("unexpected missing-member error: {error}"));
            }
            Ok(())
        })
    }
}
