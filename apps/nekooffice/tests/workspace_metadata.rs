#[path = "workspace_metadata/fixture.rs"]
mod fixture;
#[path = "workspace_metadata/validation.rs"]
mod validation;

use std::fs;

use fixture::{
    LAYOUT_ADAPTER_REL, LAYOUT_APP_REL, LAYOUT_APPEARANCE_REL, LAYOUT_DOCS_REL,
    LAYOUT_ENGINE_PACK_REL, LAYOUT_FONTS_REL, LAYOUT_LOCALIZATION_REL, LAYOUT_MIGRATION_REL,
    LAYOUT_NOTE_REL, LAYOUT_PLATFORM_REL, LAYOUT_PORT_REL, LAYOUT_RATEX_REL, LAYOUT_REFERENCE_REL,
    LAYOUT_SHELL_REL, LAYOUT_STORAGE_REL, LAYOUT_TAURI_REL, LAYOUT_TEX_REL, LAYOUT_WRITER_REL,
    metadata_case, replace_exclude_entry, repo_root, with_fixture,
};

#[test]
fn exclude_modifier_preserves_inline_and_multiline_rules() -> Result<(), String> {
    let inline =
        "[workspace]\nexclude = [\"apps/desktop/src-tauri\", \"spikes\", \"references\"]\n";
    let multiline = "[workspace]\nexclude = [\n  \"apps/desktop/src-tauri\",\n  \"spikes\",\n  \"references\",\n]\n";
    let inline_cases = [
        (
            "apps/desktop/src-tauri",
            "[workspace]\nexclude = [\"nko-100-unrelated-exclude\", \"spikes\", \"references\"]\n",
        ),
        (
            "spikes",
            "[workspace]\nexclude = [\"apps/desktop/src-tauri\", \"nko-100-unrelated-exclude\", \"references\"]\n",
        ),
        (
            "references",
            "[workspace]\nexclude = [\"apps/desktop/src-tauri\", \"spikes\", \"nko-100-unrelated-exclude\"]\n",
        ),
    ];
    let multiline_cases = [
        (
            "apps/desktop/src-tauri",
            "[workspace]\nexclude = [\n  \"nko-100-unrelated-exclude\",\n  \"spikes\",\n  \"references\",\n]\n",
        ),
        (
            "spikes",
            "[workspace]\nexclude = [\n  \"apps/desktop/src-tauri\",\n  \"nko-100-unrelated-exclude\",\n  \"references\",\n]\n",
        ),
        (
            "references",
            "[workspace]\nexclude = [\n  \"apps/desktop/src-tauri\",\n  \"spikes\",\n  \"nko-100-unrelated-exclude\",\n]\n",
        ),
    ];
    for (rules, cases) in [(inline, inline_cases), (multiline, multiline_cases)] {
        for (entry, expected) in cases {
            let changed = replace_exclude_entry(rules, entry)?;
            if changed != expected {
                return Err(format!(
                    "exclude modifier changed {entry:?} into malformed rules: {changed:?}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn product_root_metadata_contains_the_app_docs_note_storage_platform_and_migration_members()
-> Result<(), String> {
    let repo = repo_root();
    with_fixture("product-root", |fixture| {
        let manifest = repo.join("Cargo.toml");
        let app_manifest = repo.join(LAYOUT_APP_REL).join("Cargo.toml");
        let docs_manifest = repo.join(LAYOUT_DOCS_REL).join("Cargo.toml");
        let engine_pack_manifest = repo.join(LAYOUT_ENGINE_PACK_REL).join("Cargo.toml");
        let note_manifest = repo.join(LAYOUT_NOTE_REL).join("Cargo.toml");
        let tex_manifest = repo.join(LAYOUT_TEX_REL).join("Cargo.toml");
        let storage_manifest = repo.join(LAYOUT_STORAGE_REL).join("Cargo.toml");
        let platform_manifest = repo.join(LAYOUT_PLATFORM_REL).join("Cargo.toml");
        let migration_manifest = repo.join(LAYOUT_MIGRATION_REL).join("Cargo.toml");
        let localization_manifest = repo.join(LAYOUT_LOCALIZATION_REL).join("Cargo.toml");
        let appearance_manifest = repo.join(LAYOUT_APPEARANCE_REL).join("Cargo.toml");
        let fonts_manifest = repo.join(LAYOUT_FONTS_REL).join("Cargo.toml");
        let writer_manifest = repo.join(LAYOUT_WRITER_REL).join("Cargo.toml");
        metadata_case(
            &repo,
            &manifest,
            fixture.target(),
            &repo,
            &[
                app_manifest,
                docs_manifest,
                engine_pack_manifest,
                note_manifest,
                tex_manifest,
                storage_manifest,
                platform_manifest,
                migration_manifest,
                localization_manifest,
                appearance_manifest,
                fonts_manifest,
                writer_manifest,
            ],
        )
    })
}

#[test]
fn tracked_tauri_manifest_keeps_its_own_workspace() -> Result<(), String> {
    let repo = repo_root();
    with_fixture("tracked-tauri", |fixture| {
        let manifest = repo.join(LAYOUT_TAURI_REL).join("Cargo.toml");
        let expected_root = manifest
            .parent()
            .ok_or_else(|| format!("manifest has no parent: {manifest:?}"))?;
        metadata_case(
            &repo,
            &manifest,
            fixture.target(),
            expected_root,
            std::slice::from_ref(&manifest),
        )
    })
}

#[test]
fn special_character_fixture_keeps_membership() -> Result<(), String> {
    with_fixture("fixture 中文 \"quote\" \\backslash", |fixture| {
        let (workspace, manifest) = fixture.create_special_character_workspace()?;
        metadata_case(
            fixture.base(),
            &manifest,
            fixture.target(),
            &workspace,
            std::slice::from_ref(&manifest),
        )
    })
}

#[test]
fn self_contained_layout_keeps_workspace_ownership() -> Result<(), String> {
    let repo = repo_root();
    with_fixture("workspace-layout", |fixture| {
        let root_rules = fs::read_to_string(repo.join("Cargo.toml"))
            .map_err(|error| format!("read root Cargo.toml: {error}"))?;
        let layout_root = fixture.build_workspace_layout("layout", &root_rules, true)?;
        let copied_rules = fs::read_to_string(layout_root.join("Cargo.toml"))
            .map_err(|error| format!("read fixture root Cargo.toml: {error}"))?;
        if copied_rules != root_rules {
            return Err("fixture root Cargo.toml is not a verbatim copy".to_owned());
        }

        let cases: [(&str, &[&str]); 6] = [
            (
                "",
                &[
                    LAYOUT_APP_REL,
                    LAYOUT_DOCS_REL,
                    LAYOUT_ENGINE_PACK_REL,
                    LAYOUT_NOTE_REL,
                    LAYOUT_TEX_REL,
                    LAYOUT_STORAGE_REL,
                    LAYOUT_PLATFORM_REL,
                    LAYOUT_MIGRATION_REL,
                    LAYOUT_LOCALIZATION_REL,
                    LAYOUT_APPEARANCE_REL,
                    LAYOUT_FONTS_REL,
                    LAYOUT_WRITER_REL,
                ],
            ),
            (LAYOUT_TAURI_REL, &[LAYOUT_TAURI_REL]),
            (LAYOUT_RATEX_REL, &[LAYOUT_RATEX_REL]),
            (LAYOUT_SHELL_REL, &[LAYOUT_SHELL_REL]),
            (LAYOUT_ADAPTER_REL, &[LAYOUT_ADAPTER_REL, LAYOUT_PORT_REL]),
            (LAYOUT_REFERENCE_REL, &[LAYOUT_REFERENCE_REL]),
        ];
        let mut failures = Vec::new();
        for (workspace_rel, member_rels) in cases {
            let expected_root = if workspace_rel.is_empty() {
                layout_root.clone()
            } else {
                layout_root.join(workspace_rel)
            };
            let manifest = expected_root.join("Cargo.toml");
            let expected_members = member_rels
                .iter()
                .map(|member| layout_root.join(member).join("Cargo.toml"))
                .collect::<Vec<_>>();
            if let Err(error) = metadata_case(
                &layout_root,
                &manifest,
                fixture.target(),
                &expected_root,
                &expected_members,
            ) {
                failures.push(error);
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "self-contained workspace layout failed:\n{}",
                failures.join("\n")
            ))
        }
    })
}

#[test]
fn root_exclude_entries_are_required_for_standalone_packages() -> Result<(), String> {
    let repo = repo_root();
    with_fixture("exclude-negative", |fixture| {
        let root_rules = fs::read_to_string(repo.join("Cargo.toml"))
            .map_err(|error| format!("read root Cargo.toml: {error}"))?;
        let cases = [
            ("apps/desktop/src-tauri", "tauri", LAYOUT_TAURI_REL),
            ("spikes", "spikes", LAYOUT_RATEX_REL),
            ("references", "references", LAYOUT_REFERENCE_REL),
        ];
        let mut failures = Vec::new();
        for (exclude_entry, layout_name, package_rel) in cases {
            let modified_rules = match replace_exclude_entry(&root_rules, exclude_entry) {
                Ok(rules) => rules,
                Err(error) => {
                    failures.push(error);
                    continue;
                }
            };
            if modified_rules == root_rules {
                failures.push(format!(
                    "replacing exclude {exclude_entry:?} did not change root rules"
                ));
                continue;
            }
            let layout_dir = format!("layout-without-{layout_name}");
            let layout_root =
                match fixture.build_workspace_layout(&layout_dir, &modified_rules, false) {
                    Ok(root) => root,
                    Err(error) => {
                        failures.push(format!("{exclude_entry}: {error}"));
                        continue;
                    }
                };
            let root_manifest = layout_root.join("Cargo.toml");
            let app_manifest = layout_root.join(LAYOUT_APP_REL).join("Cargo.toml");
            let docs_manifest = layout_root.join(LAYOUT_DOCS_REL).join("Cargo.toml");
            let engine_pack_manifest = layout_root.join(LAYOUT_ENGINE_PACK_REL).join("Cargo.toml");
            let note_manifest = layout_root.join(LAYOUT_NOTE_REL).join("Cargo.toml");
            let tex_manifest = layout_root.join(LAYOUT_TEX_REL).join("Cargo.toml");
            let storage_manifest = layout_root.join(LAYOUT_STORAGE_REL).join("Cargo.toml");
            let platform_manifest = layout_root.join(LAYOUT_PLATFORM_REL).join("Cargo.toml");
            let migration_manifest = layout_root.join(LAYOUT_MIGRATION_REL).join("Cargo.toml");
            let localization_manifest =
                layout_root.join(LAYOUT_LOCALIZATION_REL).join("Cargo.toml");
            let appearance_manifest = layout_root.join(LAYOUT_APPEARANCE_REL).join("Cargo.toml");
            let fonts_manifest = layout_root.join(LAYOUT_FONTS_REL).join("Cargo.toml");
            let writer_manifest = layout_root.join(LAYOUT_WRITER_REL).join("Cargo.toml");
            // Prove the mutated copy is still valid TOML with the same root
            // members before attributing a standalone failure to ownership.
            if let Err(error) = metadata_case(
                &layout_root,
                &root_manifest,
                fixture.target(),
                &layout_root,
                &[
                    app_manifest,
                    docs_manifest,
                    engine_pack_manifest,
                    note_manifest,
                    tex_manifest,
                    storage_manifest,
                    platform_manifest,
                    migration_manifest,
                    localization_manifest,
                    appearance_manifest,
                    fonts_manifest,
                    writer_manifest,
                ],
            ) {
                failures.push(format!(
                    "mutated root after replacing exclude {exclude_entry:?} is not a valid app-and-docs workspace: {error}"
                ));
                continue;
            }
            let expected_root = layout_root.join(package_rel);
            let manifest = expected_root.join("Cargo.toml");
            match metadata_case(
                &layout_root,
                &manifest,
                fixture.target(),
                &expected_root,
                std::slice::from_ref(&manifest),
            ) {
                Ok(()) => failures.push(format!(
                    "replacing exclude {exclude_entry:?} still let metadata claim {package_rel}"
                )),
                Err(error) => {
                    if !is_workspace_ownership_rejection(&error) {
                        failures.push(format!(
                            "replacing exclude {exclude_entry:?} failed unexpectedly: {error}"
                        ));
                    }
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "root exclude negative controls failed:\n{}",
                failures.join("\n")
            ))
        }
    })
}

fn is_workspace_ownership_rejection(error: &str) -> bool {
    // Bind negative controls to Cargo's workspace ownership failure or validator
    // root/member mismatch, not any generic non-zero or workspace-containing error.
    let cargo_not_member = error.contains("failed with Some(101)")
        && error.contains("current package believes it's in a workspace when it's not");
    let root_mismatch = error.contains("workspace_root") && error.contains("!= expected");
    let member_mismatch =
        error.contains("workspace member manifests") && error.contains("!= expected");
    cargo_not_member || root_mismatch || member_mismatch
}
