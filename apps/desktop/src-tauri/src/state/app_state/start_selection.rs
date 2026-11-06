use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::super::launch::start_refusal;
use super::super::registry_access::{edit_registry, registry_for};
use super::AgentRuntimeState;
use crate::agent_runtime::registry::{AgentRegistry, DEFAULT_PROFILE};

const EMPTY_REGISTRY: &str = "no ACP engine is registered; add one in Settings -> Agents";

/// Resolves the pair a start will use, refusing before any profile or process is touched.
///
/// An empty registry, a name that is not registered, and a registration that is switched off are
/// three different user actions, so they answer with three different sentences. This runs before
/// [`super::AgentRuntimeState`] opens a profile or claims an instance, which is what keeps a failed
/// selection from leaving either behind.
fn selection(
    registry: &AgentRegistry,
    agent_id: Option<&str>,
    profile_id: Option<&str>,
) -> Result<(String, String), String> {
    if registry.registrations().next().is_none() {
        return Err(EMPTY_REGISTRY.to_string());
    }
    let requested = agent_id
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if registry.default_agent_id().is_empty() {
                // Every registration is switched off when no default could be settled. Naming the
                // first one lets the disabled sentence below tell the user what to switch back on.
                registry
                    .registrations()
                    .next()
                    .map(|registration| registration.agent_id.clone())
                    .unwrap_or_default()
            } else {
                registry.default_agent_id().to_string()
            }
        });
    let registration = registry
        .get(&requested)
        .ok_or_else(|| format!("no ACP engine named {requested} is registered"))?;
    if !registration.enabled {
        return Err(format!(
            "the registered ACP engine {requested} is switched off"
        ));
    }
    let agent_id = requested.as_str();
    let profile_id = profile_id.map(str::to_string).unwrap_or_else(|| {
        if registry
            .profile_owners()
            .get(DEFAULT_PROFILE)
            .is_some_and(|owner| owner == agent_id)
        {
            DEFAULT_PROFILE.to_string()
        } else {
            // A full digest is a stable, valid 64-byte component even for maximum-length IDs.
            format!("{:x}", Sha256::digest(agent_id.as_bytes()))
        }
    });
    // Validate before opening any profile files: ownership protects stored credentials.
    let mut checked = registry.clone();
    checked
        .bind_profile(&profile_id, agent_id)
        .map_err(|error| start_refusal(&error))?;
    Ok((agent_id.to_string(), profile_id))
}

pub(super) fn selected_registry(
    state: &AgentRuntimeState,
    managed: &Path,
    agent_id: Option<&str>,
    profile_id: Option<&str>,
) -> Result<(Arc<AgentRegistry>, String, String), String> {
    let registry = registry_for(state, managed)?;
    let (agent_id, profile_id) = selection(&registry, agent_id, profile_id)?;
    if registry.profile_owners().contains_key(&profile_id) {
        return Ok((registry, agent_id, profile_id));
    }
    drop(registry);
    edit_registry(state, managed, |registry| {
        registry.bind_profile(&profile_id, &agent_id)
    })?
    .map_err(|error| start_refusal(&error))?;
    Ok((registry_for(state, managed)?, agent_id, profile_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_runtime::registry::{AgentRegistration, EnvPolicy, InstallSource};
    use std::path::PathBuf;

    fn external(agent_id: &str, enabled: bool) -> AgentRegistration {
        AgentRegistration {
            agent_id: agent_id.to_string(),
            display_name: agent_id.to_string(),
            source: InstallSource::External,
            program: PathBuf::from("/bin/true"),
            args: Vec::new(),
            env: EnvPolicy::UserEnvironment,
            env_extra: Vec::new(),
            enabled,
            adapter_id: "generic-acp".to_string(),
            reported_version: None,
        }
    }

    fn registry() -> AgentRegistry {
        let mut registry = AgentRegistry::new();
        registry.register(external("default-engine", true)).unwrap();
        registry.register(external("external", true)).unwrap();
        registry.set_default_if_unregistered("default-engine");
        registry
    }

    #[test]
    fn fallback_default_uses_its_own_profile_after_deletion() {
        let mut registry = AgentRegistry::new();
        for id in ["first", "second"] {
            registry.register(external(id, true)).unwrap();
        }
        registry.set_default_if_unregistered("first");
        registry.remove("first").unwrap();
        let (agent, profile) = selection(&registry, None, None).unwrap();
        assert_eq!(agent, "second");
        assert_ne!(profile, "default");
        registry.bind_profile(&profile, &agent).unwrap();
        // The orphan binding survives, so the deleted engine's credentials stay unreachable.
        assert_eq!(registry.profile_owners()["default"], "first");
    }

    #[test]
    fn an_empty_registry_is_refused_actionably() {
        let registry = AgentRegistry::new();
        assert_eq!(
            selection(&registry, None, None).unwrap_err(),
            EMPTY_REGISTRY
        );
        assert_eq!(
            selection(&registry, Some("missing"), None).unwrap_err(),
            EMPTY_REGISTRY
        );
    }

    #[test]
    fn an_unknown_explicit_engine_is_named() {
        let registry = registry();
        assert_eq!(
            selection(&registry, Some("missing"), None).unwrap_err(),
            "no ACP engine named missing is registered"
        );
    }

    #[test]
    fn a_switched_off_engine_is_refused_by_name() {
        let mut registry = AgentRegistry::new();
        registry.register(external("off", false)).unwrap();
        let expected = "the registered ACP engine off is switched off";
        assert_eq!(
            selection(&registry, Some("off"), None).unwrap_err(),
            expected
        );
        // With no default to start on, the no-argument path names the only registration rather
        // than reporting an empty id.
        assert_eq!(selection(&registry, None, None).unwrap_err(), expected);
    }

    #[test]
    fn selected_agent_keeps_default_and_external_profiles_separate() {
        let registry = registry();
        let default = selection(&registry, None, None).unwrap();
        assert_eq!(
            default,
            (registry.default_agent_id().into(), "default".into())
        );
        let external = selection(&registry, Some("external"), None).unwrap();
        assert_eq!(external.0, "external");
        assert_ne!(external.1, default.1);
        assert!(external.1.len() <= 64);
        assert_eq!(
            external,
            selection(&registry, Some("external"), None).unwrap()
        );
    }

    #[test]
    fn selected_agent_cannot_borrow_another_agents_profile() {
        let registry = registry();
        assert!(selection(&registry, Some("external"), Some("default")).is_err());
        assert!(selection(&registry, Some("missing"), None).is_err());
        assert!(selection(&registry, Some("external"), Some("../escape")).is_err());
    }

    fn provisional_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "selected-agent-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
    }

    #[test]
    fn selected_agent_binds_once_and_refuses_edits_during_a_start() {
        let directory = provisional_root();
        std::fs::create_dir_all(&directory).unwrap();
        let state = AgentRuntimeState::default();
        *state.registry.lock().unwrap() = Some(Arc::new(registry()));
        let shared = registry_for(&state, &directory).unwrap();
        assert!(selected_registry(&state, &directory, Some("external"), None).is_err());
        drop(shared);
        let (registry, agent, profile) =
            selected_registry(&state, &directory, Some("external"), None).unwrap();
        assert_eq!(registry.profile_owners().get(&profile), Some(&agent));
        let (_, repeated_agent, repeated_profile) =
            selected_registry(&state, &directory, Some("external"), None).unwrap();
        assert_eq!((agent, profile), (repeated_agent, repeated_profile));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn an_empty_registry_leaves_no_profile_or_instance_behind() {
        let directory = provisional_root();
        std::fs::create_dir_all(&directory).unwrap();
        let state = AgentRuntimeState::default();
        *state.registry.lock().unwrap() = Some(Arc::new(AgentRegistry::new()));
        let error = match selected_registry(&state, &directory, None, None) {
            Err(error) => error,
            Ok(_) => panic!("an empty registry must refuse the start"),
        };
        assert_eq!(error, EMPTY_REGISTRY);
        assert!(!directory.join("agent-profiles").exists());
        assert!(state.instance.lock().unwrap().is_none());
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
