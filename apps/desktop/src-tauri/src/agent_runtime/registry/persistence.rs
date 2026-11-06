//! Credential-free registry snapshots and the injected storage transaction boundary.

use super::{AgentRegistration, AgentRegistry, EnvPolicy, InstallSource};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

pub trait RegistryStorage {
    fn read(&self) -> Result<Option<String>, String>;
    /// An error must leave the previously committed document intact.
    fn write(&self, document: &str) -> Result<(), String>;
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegistryDocument {
    version: u32,
    #[serde(default)]
    presets_initialized: bool,
    #[serde(default)]
    default_agent_id: Option<String>,
    registrations: Vec<ExternalDefinition>,
    profile_owners: BTreeMap<String, String>,
}

// Environment values and credentials have no representation in the persistent schema.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExternalDefinition {
    agent_id: String,
    display_name: String,
    program: PathBuf,
    args: Vec<String>,
    enabled: bool,
    adapter_id: String,
}

impl AgentRegistry {
    pub fn needs_preset_seed(storage: &dyn RegistryStorage) -> Result<bool, String> {
        let Some(document) = storage.read()? else {
            return Ok(true);
        };
        let document: RegistryDocument = serde_json::from_str(&document)
            .map_err(|error| format!("cannot read agent registry: {error}"))?;
        Ok(!document.presets_initialized)
    }

    pub fn load_persisted(&mut self, storage: &dyn RegistryStorage) -> Result<(), String> {
        let Some(document) = storage.read()? else {
            return Ok(());
        };
        let document: RegistryDocument = serde_json::from_str(&document)
            .map_err(|error| format!("cannot read agent registry: {error}"))?;
        if document.version != 1 {
            return Err("unsupported agent registry version".into());
        }
        let mut candidate = self.clone();
        let persisted_default = document.default_agent_id.clone();
        for entry in document.registrations {
            candidate
                .register(AgentRegistration {
                    agent_id: entry.agent_id,
                    display_name: entry.display_name,
                    program: entry.program,
                    args: entry.args,
                    enabled: entry.enabled,
                    adapter_id: entry.adapter_id,
                    source: InstallSource::External,
                    env: EnvPolicy::UserEnvironment,
                    env_extra: Vec::new(),
                    reported_version: None,
                })
                .map_err(|error| format!("invalid saved agent registration: {error:?}"))?;
        }
        for (profile, owner) in document.profile_owners {
            super::validation::validate_id("profile_id", &profile)
                .and_then(|()| super::validation::validate_id("agent_id", &owner))
                .map_err(|error| format!("invalid saved profile owner: {error:?}"))?;
            if candidate
                .profiles
                .get(&profile)
                .is_some_and(|existing| existing != &owner)
            {
                if profile != super::DEFAULT_PROFILE {
                    return Err("saved profile ownership conflicts with an existing binding".into());
                }
            }
            // Orphan bindings intentionally survive deletion so another agent cannot claim
            // the deleted engine's credentials or history on a later launch.
            candidate.profiles.insert(profile, owner);
        }
        // The persisted preference wins only while it is still startable. A snapshot from an
        // edition that shipped OpenCode may name `opencode` with no such registration here: that
        // is an orphaned preference, not a corrupt document, so fall through to the first enabled
        // registration instead of refusing to load.
        if let Some(default_agent_id) = persisted_default.as_deref().filter(|id| !id.is_empty()) {
            if candidate
                .get(default_agent_id)
                .is_some_and(|registration| registration.enabled)
            {
                candidate.set_default_to(default_agent_id);
            }
        }
        let first_enabled = candidate
            .registrations()
            .find(|registration| registration.enabled)
            .map(|registration| registration.agent_id.clone());
        if let Some(first_enabled) = first_enabled {
            candidate.set_default_if_unregistered(&first_enabled);
        }
        *self = candidate;
        Ok(())
    }

    pub fn persisted_document(&self) -> Result<String, String> {
        let registrations = self
            .registrations()
            .map(|entry| ExternalDefinition {
                agent_id: entry.agent_id.clone(),
                display_name: entry.display_name.clone(),
                program: entry.program.clone(),
                args: entry.args.clone(),
                enabled: entry.enabled,
                adapter_id: entry.adapter_id.clone(),
            })
            .collect();
        serde_json::to_string_pretty(&RegistryDocument {
            version: 1,
            presets_initialized: true,
            default_agent_id: Some(self.default_agent_id().to_string()),
            registrations,
            profile_owners: self.profile_owners(),
        })
        .map_err(|error| format!("cannot encode agent registry: {error}"))
    }

    pub fn edit_persisted<T>(
        &mut self,
        storage: &dyn RegistryStorage,
        change: impl FnOnce(&mut Self) -> T,
    ) -> Result<T, String> {
        let before = self.persisted_document()?;
        let mut candidate = self.clone();
        let answer = change(&mut candidate);
        let after = candidate.persisted_document()?;
        // Publish to disk before replacing memory. The shared live-instance table is kept,
        // but definitions and profile ownership cannot leak out of a failed transaction.
        if after != before {
            storage.write(&after)?;
        }
        *self = candidate;
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MemoryStorage(Option<String>);

    impl RegistryStorage for MemoryStorage {
        fn read(&self) -> Result<Option<String>, String> {
            Ok(self.0.clone())
        }

        fn write(&self, _document: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn document(default_agent_id: &str, entries: &[(&str, bool)]) -> MemoryStorage {
        let registrations: Vec<serde_json::Value> = entries
            .iter()
            .map(|(agent_id, enabled)| {
                serde_json::json!({
                    "agentId": agent_id,
                    "displayName": agent_id,
                    "program": "/bin/true",
                    "args": [],
                    "enabled": enabled,
                    "adapterId": "generic-acp",
                })
            })
            .collect();
        MemoryStorage(Some(
            serde_json::json!({
                "version": 1,
                "presetsInitialized": true,
                "defaultAgentId": default_agent_id,
                "registrations": registrations,
                "profileOwners": { "default": "opencode" },
            })
            .to_string(),
        ))
    }

    fn loaded(storage: &MemoryStorage) -> AgentRegistry {
        let mut registry = AgentRegistry::new();
        registry.load_persisted(storage).unwrap();
        registry
    }

    #[test]
    fn a_persisted_default_survives_while_it_is_registered_and_enabled() {
        let storage = document("zeta", &[("alpha", true), ("zeta", true)]);
        let registry = loaded(&storage);
        assert_eq!(registry.default_agent_id(), "zeta");
        assert_eq!(registry.profile_owners()["default"], "opencode");
    }

    #[test]
    fn an_orphaned_opencode_default_falls_back_to_the_first_enabled() {
        let storage = document("opencode", &[("beta", true), ("alpha", true)]);
        let registry = loaded(&storage);
        assert_eq!(registry.default_agent_id(), "alpha");
        // The orphaned binding stays, so a later OpenCode registration cannot inherit another
        // engine's credentials or history.
        assert_eq!(registry.profile_owners()["default"], "opencode");
    }

    #[test]
    fn a_disabled_persisted_default_falls_back_to_the_first_enabled() {
        let storage = document("zeta", &[("zeta", false), ("alpha", true), ("beta", true)]);
        let registry = loaded(&storage);
        assert_eq!(registry.default_agent_id(), "alpha");
    }

    #[test]
    fn an_empty_snapshot_with_an_orphaned_default_loads_without_a_default() {
        let storage = document("opencode", &[]);
        let registry = loaded(&storage);
        assert_eq!(registry.default_agent_id(), "");
        assert_eq!(registry.profile_owners()["default"], "opencode");
    }
}
