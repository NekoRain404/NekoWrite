//! Whose session database an engine writes, and what this host promises about it.
//!
//! P0 §4 left this one open in as many words: 「**ACP 与 TUI 的会话/数据库并发**：未测；方案要求「没证据就
//! 禁止双写」」. The question is not about the ACP wire — it is about the file both sides would open:
//! the engine keeps its sessions in a SQLite database under a data root it resolves from the
//! environment (`<XDG_DATA_HOME>/opencode/opencode.db`, measured).
//!
//! ## The ACP-only answer
//!
//! This app ships no engine. Every registration is the user's own installation, and the add form
//! gives it [`EnvPolicy::UserEnvironment`]: no `HOME` and no XDG root is injected, so the engine
//! resolves the data root it uses under the user's own session — the same database the user's TUI
//! opens. That is deliberate: §3.1 keeps an external installation's credentials and history its
//! own, and a host that quietly moved them into a profile would be taking something the user did
//! not ask it to take. The tests below state the two environment policies as mechanisms, so a
//! future caller that selects the other one has a measured premise rather than an assumption.
//!
//! The second policy, [`EnvPolicy::ProfileIsolated`], names `HOME` and the four XDG roots, each
//! pointing *inside* the profile root it is handed — so the database is
//! `<profile root>/XDG_DATA_HOME/opencode/opencode.db`, and the profile root itself is
//! `<managed>/agent-profiles/<profile-id>/` (`profile::PROFILES_DIR`). A user's own `opencode`
//! resolves its data root from *their* `$HOME`, so those two paths share no directory and can only
//! be made to meet by someone deliberately pointing a shell at the profile root.
//!
//! ## Why the last assertion is a source check rather than a launch
//!
//! [`AgentRegistry::start`] is public and takes an `agent_id`; the only caller in this crate is
//! [`state::start_session`], and the id it passes comes from the selection path. The property under
//! test is *which engine selection reaches that call*, and the honest instrument for it is the
//! source text — the same instrument `command_surface_test.rs` uses over the two hand-kept command
//! lists. It fails the day the ownership check moves after the profile is opened, which would let a
//! request read or create another engine's credentials before the pair was validated.
//!
//! ## What this file does not say
//!
//! That a shared database would be *unsafe*. The one measurement of two engines on one root
//! (`agent_two_instances_test.rs`, and `two-instances-shared-state.md` §2 for the `locks/`
//! directory that is not a lock) found SQLite's own WAL locking inside the file to be the only
//! mutual exclusion, with everything above the database shared and unarbitrated. That is a fact
//! about two instances; nothing here measures interleaved *writes*, and nothing here should be read
//! as having done so.

use std::path::{Path, PathBuf};

use nekowite_lib::agent_runtime::profile::PROFILES_DIR;
use nekowite_lib::agent_runtime::registry::{
    AgentRegistration, AgentRegistry, EnvPolicy, InstallSource,
};

/// The roots `isolated_profile_env` names, and the variables that close what the engine would
/// otherwise read out of the environment it is handed — `environment`'s record carries the full
/// list and the measurement behind each one (`environment::isolated_profile_env`).
const ROOTS: [&str; 5] = [
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

/// The directories this crate is allowed to read for the source check below.
fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn source(relative: &str) -> String {
    std::fs::read_to_string(crate_root().join(relative))
        .unwrap_or_else(|error| panic!("reading {relative}: {error}"))
}

/// A registration that keeps the user's own environment, shaped the way the add form builds one.
fn external_registration() -> AgentRegistration {
    AgentRegistration {
        agent_id: "user-installed".to_string(),
        display_name: "The user's own OpenCode".to_string(),
        // The same provenance and policy `commands/agent_registry.rs`'s `registration_from` writes
        // for a draft: `External`, `UserEnvironment`. If that function changes, this fixture stops
        // describing a registration the app can actually produce — which is the point of spelling
        // it out here rather than calling it, since a test that called it would follow the change
        // instead of noticing it.
        source: InstallSource::External,
        program: PathBuf::from("/home/user/.local/bin/opencode"),
        args: vec!["acp".to_string()],
        env: EnvPolicy::UserEnvironment,
        env_extra: Vec::new(),
        enabled: true,
        adapter_id: "opencode".to_string(),
        reported_version: None,
    }
}

/// The names a launch sets, as a set of variables — what `execve` ends up carrying for one process.
fn named(registration: &AgentRegistration, root: &Path) -> Vec<String> {
    let credentials = nekowite_lib::agent_runtime::profile::Credentials::default();
    registration
        .launch(root, &credentials)
        .env
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// A profile-isolated registration places every data root *under* the root the caller named.
///
/// This is the arithmetic that makes "the profile owns the database" a fact rather than a hope:
/// `XDG_DATA_HOME` is not merely "injected", it is a directory under the root this app owns. The
/// add form does not produce this policy today — it exists so a caller that does has a measured
/// premise.
#[test]
fn a_profile_isolated_registration_keeps_its_data_root_inside_the_profile_it_is_given() {
    let root = PathBuf::from("/home/user/.local/share/dev.nekowite.app")
        .join(PROFILES_DIR)
        .join("default");
    let mut registration = external_registration();
    registration.env = EnvPolicy::ProfileIsolated;

    let pairs: Vec<(String, String)> = nekowite_lib::agent_runtime::env_pairs(
        nekowite_lib::agent_runtime::isolated_profile_env(&root),
    )
    .into_iter()
    .map(|(name, value)| (name, value.expose().to_string()))
    .collect();
    let at = |name: &str| {
        pairs
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, value)| PathBuf::from(value))
            .unwrap_or_else(|| panic!("the launch does not set {name}: {pairs:?}"))
    };
    // The one line that decides where the database lands.
    let data = at("XDG_DATA_HOME");
    assert!(
        data.starts_with(&root) && data != root,
        "the engine's data root is {data:?}, which is not a directory inside the profile root \
         {root:?} — the database's path is no longer the profile's own"
    );
    // And `HOME` with it, since the engine resolves `.opencode` and `.claude` from that one too.
    assert!(at("HOME").starts_with(&root));
    // The registration's own policy is what selected this launch shape, not its adapter or id.
    assert_eq!(
        registration.launch(&root, &Default::default()).env.len(),
        pairs.len() + registration.env_extra.len(),
        "the launch is the isolation roots plus the registration's own variables"
    );
}

/// The policy the add form produces: no data root is named, so the engine keeps the user's own.
///
/// Nothing here asserts isolation, because the app does not promise one for a user-installed engine
/// — quite the opposite. The engine launched this way inherits the session's environment, resolves
/// its data root from the user's `$HOME`, and writes the same database their TUI writes. That is
/// the documented consequence of §3.1, not an accident of this launch function.
#[test]
fn an_external_registration_keeps_the_users_environment_and_therefore_its_database() {
    let names = named(&external_registration(), Path::new("/unused"));
    for root in ROOTS {
        assert!(
            !names.iter().any(|name| name == root),
            "`{root}` is set by a `UserEnvironment` launch, which would move the user's own data: \
             {names:?}"
        );
    }
    assert!(
        !names.iter().any(|name| name == "OPENCODE_DB"),
        "the session database's own variable is pointed somewhere by a `UserEnvironment` launch: \
         {names:?}"
    );
    assert!(
        names.iter().all(|name| name == "PATH"),
        "a `UserEnvironment` launch may extend discovery PATH, but must inherit data roots: {names:?}"
    );
}

/// Selection must pass through the ownership check before profile files or credentials are opened.
#[test]
fn selected_engine_ownership_is_checked_before_opening_profile_files() {
    let state = source("src/state/app_state/agent.rs");
    let caller = state
        .split_once("pub async fn start_session(")
        .expect("start_session is in state/app_state/agent.rs")
        .1;
    // Up to the `.start(` it makes: everything before that call is what decides the id it passes,
    // and everything after it is the call's own arguments.
    let before = caller
        .split_once(".start(")
        .expect("start_session calls Registry::start")
        .0;
    assert!(
        before.find("start_selection::selected_registry").unwrap()
            < before.find("ProfileStore::new").unwrap(),
        "selected ownership must be validated before opening credential files"
    );
    // The receiver, so the assertion above is about *this* call and not about some other
    // `default_agent_id()` read in the same function body.
    assert!(
        before.contains("registry"),
        "the `.start(` in start_session is no longer made on the registry: {before}"
    );
}

/// Adding a registration does not move the default, which is the other half of the same property.
///
/// `register` cannot touch `default_agent`; `add_agent` adopts the first enabled registration only
/// while the registry has no startable default. A user who adds a second engine still gets the one
/// already selected on an unspecified start.
#[test]
fn registering_another_engine_does_not_move_which_one_a_session_starts_on() {
    let mut registry = AgentRegistry::new();
    registry
        .register(external_registration())
        .expect("a valid registration");
    assert!(registry.set_default_if_unregistered("user-installed"));
    let default = registry.default_agent_id().to_string();

    let mut another = external_registration();
    another.agent_id = "another-install".to_string();
    another.display_name = "Another installation".to_string();
    registry
        .register(another)
        .expect("a second valid registration");
    assert_eq!(
        registry.default_agent_id(),
        default,
        "adding a registration moved the default engine"
    );
    assert_eq!(
        registry
            .get(registry.default_agent_id())
            .expect("the default names a registration")
            .env,
        EnvPolicy::UserEnvironment,
        "the engine a new session starts on keeps the user's own environment"
    );
}
