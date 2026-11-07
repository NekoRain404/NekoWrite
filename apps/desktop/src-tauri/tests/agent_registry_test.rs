//! R8 (definitions) — which engine this app may start, and what a registration is allowed to say.
//!
//! §3.4 splits agent handling in two, and this file is the definition half: the default selection
//! the registry resolves from what is registered, the path and argument array a user typed
//! (§3.4.3), the environment policy, and the capability and configuration declarations that belong
//! to the engine's adapter (§3.4.5, §3.4.6). Every engine here is an external installation — this
//! app ships none.
//! The identity half — two engines running at once and not crossing streams — is
//! `agent_isolation_test.rs`; the split is by behaviour domain, as §9 asks for files over the
//! budget.
//!
//! The engine half is T2's fixture (`tests/fixtures/agent/fake_agent.sh`), unmodified.
//!
//! Module inclusion: `agent_runtime/mod.rs` declares `registry` and `adapters`,
//! and `lib.rs` declares `agent_runtime` — the registration this test used to do
//! by hand with `#[path]`, which is what a test does while the files that
//! register the tree belong to another task. The path is gone; the modules
//! imported below are the library's own.

use nekowite_lib::agent_runtime;
use nekowite_lib::agent_runtime::live_notes::{
    LiveNoteQuestion, LiveNoteTable, LiveNoteWindows, LiveNotes,
};

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent_runtime::adapters::{self, Capability, ConfigAuthoring, HostFeature};
use agent_runtime::events::{AgentEventEnvelope, AgentEventKind};
use agent_runtime::fs_capability::VaultFiles;
use agent_runtime::profile::Credentials;
use agent_runtime::registry::{
    redacted_env, AgentInstance, AgentRegistration, AgentRegistry, EnvPolicy, InstallSource,
    ProgramState, RegistryError, UpdatePolicy, DEFAULT_PROFILE,
};
use agent_runtime::secret::Secret;
use agent_runtime::session::AgentRuntimeEvents;

/// Generous enough that a slow machine does not flake, short enough that a hang fails the run
/// rather than the suite's timeout.
const PATIENCE: Duration = Duration::from_secs(10);

/// No test here touches a vault: the fixture sends no `fs/*` request of its own, so reaching this
/// would mean something unexpected was being served rather than a stub to fill in.
struct NoVault;

impl VaultFiles for NoVault {
    fn frontend_path(&self, _: &str, _: &str) -> Result<String, String> {
        panic!("this test must not ask a window about a note")
    }
    fn read(&self, _: &str, _: &str) -> Result<String, String> {
        panic!("this test must not read a vault")
    }
    fn write(&self, _: &str, _: &str, _: &str) -> Result<Option<String>, String> {
        panic!("this test must not write a vault")
    }
}

/// The window side, for a test that never reads a note: no window is registered for any vault,
/// so a read would be refused rather than served from disk — the direction the seam is built to
/// fail in, which keeps a test that does not exercise reads honest about it.
struct NoWindow;

impl LiveNoteWindows for NoWindow {
    fn ask(&self, _question: &LiveNoteQuestion) -> usize {
        0
    }
}

fn fixture_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agent/fake_agent.sh")
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nkw-registry-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A registration for the fixture engine written the way §3.4.3 has a user write one: an absolute
/// path to a program, and the arguments as an array.
fn fixture_agent(agent_id: &str, behaviour: &str) -> AgentRegistration {
    AgentRegistration {
        agent_id: agent_id.to_string(),
        display_name: format!("Fake {agent_id}"),
        source: InstallSource::External,
        program: PathBuf::from("/bin/sh"),
        args: vec![
            fixture_script().to_string_lossy().into_owned(),
            behaviour.to_string(),
        ],
        env: EnvPolicy::UserEnvironment,
        env_extra: Vec::new(),
        enabled: true,
        adapter_id: adapters::generic_acp::ADAPTER_ID.to_string(),
        reported_version: None,
    }
}

/// The measured OpenCode adapter on an external registration, with the profile-isolated policy
/// the launch assertions need. Discovery writes the same adapter id for a user-installed OpenCode;
/// the policy is a property of the registration, not of a build.
fn profile_isolated_agent() -> AgentRegistration {
    let mut registration = fixture_agent("opencode", "good");
    registration.adapter_id = adapters::opencode::ADAPTER_ID.to_string();
    registration.env = EnvPolicy::ProfileIsolated;
    registration
}

/// Start one engine, or the refusal that stopped it: the five arguments spelled once.
async fn try_start(
    registry: &AgentRegistry,
    agent_id: &str,
    profile_id: &str,
    vault_id: &str,
    root: &Path,
) -> Result<AgentInstance, RegistryError> {
    registry
        .start(
            agent_id,
            profile_id,
            vault_id,
            root,
            &Credentials::default(),
            false,
            Arc::new(NoVault),
            LiveNotes::new(Arc::new(LiveNoteTable::new()), Arc::new(NoWindow)),
        )
        .await
}

/// Start one engine and finish its handshake, so a test can talk to it.
async fn started(
    registry: &AgentRegistry,
    agent_id: &str,
    profile_id: &str,
    vault_id: &str,
    root: &Path,
) -> AgentInstance {
    let instance = try_start(registry, agent_id, profile_id, vault_id, root)
        .await
        .expect("the fixture engine should start");
    instance
        .runtime()
        .initialize()
        .await
        .expect("the fixture engine should initialize");
    instance
}

async fn next_event(events: &mut AgentRuntimeEvents) -> AgentEventEnvelope {
    tokio::time::timeout(PATIENCE, events.next_event())
        .await
        .expect("an event should arrive")
        .expect("the runtime should still be running")
}

/// Reads events until `stop` says so, so a test asserts on a whole run rather than on whichever
/// event arrived first.
async fn events_until(
    events: &mut AgentRuntimeEvents,
    mut stop: impl FnMut(&AgentEventEnvelope) -> bool,
) -> Vec<AgentEventEnvelope> {
    let mut collected = Vec::new();
    loop {
        let event = next_event(events).await;
        let done = stop(&event);
        collected.push(event);
        if done {
            return collected;
        }
    }
}

fn texts(events: &[AgentEventEnvelope]) -> Vec<String> {
    events
        .iter()
        .filter(|event| event.kind == AgentEventKind::TextDelta)
        .filter_map(|event| event.payload.get("text")?.as_str().map(str::to_string))
        .collect()
}

/// The error a call that must be refused produced, or a failure.
fn refused<T>(result: Result<T, RegistryError>) -> RegistryError {
    match result {
        Ok(_) => panic!("expected a refusal, got a running instance"),
        Err(error) => error,
    }
}

/// Opens a session on a started instance and returns the engine's own session id.
async fn open_session(instance: &mut AgentInstance, root: &Path) -> String {
    instance
        .runtime()
        .open_session(root)
        .await
        .expect("session/new")
        .session_id
}

/// Prompts, then reads the run to its end.
async fn run_to_finish(
    instance: &mut AgentInstance,
    session_id: &str,
    prompt: &str,
) -> Vec<AgentEventEnvelope> {
    instance
        .runtime()
        .prompt(session_id, prompt, &[])
        .expect("prompt");
    let events = instance
        .events_mut()
        .expect("the fixture's reader is still here");
    events_until(events, |event| event.kind == AgentEventKind::RunFinished).await
}

#[test]
fn the_first_registered_external_engine_becomes_the_default() {
    let mut registry = AgentRegistry::empty();
    assert_eq!(registry.default_agent_id(), "", "nothing is registered yet");
    assert_eq!(registry.registrations().count(), 0);

    registry
        .register(fixture_agent("fake-a", "good"))
        .expect("registers");
    assert!(registry.set_default_if_unregistered("fake-a"));

    let registration = registry
        .get(registry.default_agent_id())
        .expect("the default agent is a registration");
    assert_eq!(registry.default_agent_id(), "fake-a");
    assert_eq!(registration.source, InstallSource::External);
    assert_eq!(registration.display_name, "Fake fake-a");
    assert_eq!(
        registration.args,
        vec![
            fixture_script().to_string_lossy().into_owned(),
            "good".to_string()
        ],
        "the arguments stay an array, apart from the program"
    );
    assert_eq!(registration.adapter_id, adapters::generic_acp::ADAPTER_ID);
    assert_eq!(registration.env, EnvPolicy::UserEnvironment);
    assert!(registration.enabled, "a new session starts on it");
    assert_eq!(
        registry.registrations().count(),
        1,
        "and it is the only one"
    );
    assert_eq!(registration.program_state(), ProgramState::Launchable);
    assert!(registration.validate().is_ok());
    // The default profile is bound to it, so the first-run flow has one to use. Rebinding the same
    // pair is the idempotent re-submit a settings form makes; another agent's id is not free to take.
    assert!(registry.bind_profile(DEFAULT_PROFILE, "fake-a").is_ok());
    assert!(registry
        .bind_profile(DEFAULT_PROFILE, "nobody-registered")
        .is_err());

    // The default may be switched off only by first choosing another one: a new-session menu with
    // nothing to preselect is not a state this app has.
    assert!(matches!(
        registry.set_enabled("fake-a", false),
        Err(RegistryError::IsDefault { .. })
    ));
}

#[test]
fn a_program_path_and_its_arguments_are_validated_apart() {
    use std::os::unix::fs::PermissionsExt;
    // The path half: a relative path can never work, because this process's working directory is
    // the app's and not the user's — a bare `opencode` must be refused, not searched for on a PATH
    // this host does not have.
    let mut registration = fixture_agent("fake-a", "good");
    registration.program = PathBuf::from("opencode");
    assert!(matches!(
        registration.validate(),
        Err(RegistryError::Program {
            state: ProgramState::NotAbsolute,
            ..
        })
    ));
    // The two states the filesystem has to supply, on a path that is otherwise well formed.
    let dir = temp_dir("states");
    let a_directory = dir.join("not-a-program");
    fs::create_dir(&a_directory).expect("a directory");
    registration.program = a_directory;
    assert_eq!(registration.program_state(), ProgramState::NotAFile);
    let plain = dir.join("plain");
    fs::write(&plain, "#!/bin/sh\n").expect("a file");
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).expect("no executable bit");
    registration.program = plain;
    assert_eq!(registration.program_state(), ProgramState::NotExecutable);
    // The argument half, on a registration whose path is fine: the error names the argument's
    // position, which is what a form has to point at.
    registration.program = PathBuf::from("/bin/sh");
    registration.args = vec![
        fixture_script().to_string_lossy().into_owned(),
        "a\0b".to_string(),
    ];
    assert!(matches!(
        registration.validate(),
        Err(RegistryError::Argument { index: 1 })
    ));
    // Both wrong at once: the path is reported first, and fixing it reveals the argument rather
    // than hiding it — the two checks stand on separate evidence.
    let mut both = registration.clone();
    both.program = PathBuf::from("relative/opencode");
    assert!(matches!(
        both.validate(),
        Err(RegistryError::Program { .. })
    ));
    both.program = PathBuf::from("/bin/sh");
    assert!(matches!(
        both.validate(),
        Err(RegistryError::Argument { index: 1 })
    ));
    registration.args = vec![fixture_script().to_string_lossy().into_owned()];
    assert!(registration.validate().is_ok(), "wrong in neither way");
}

#[tokio::test]
async fn a_program_path_and_an_argument_containing_spaces_are_launched_whole() {
    // §11.1's 「参数含空格」, in the one form that can fail: a shell — or anything that joined the
    // array into a command line — splits on spaces, and neither the interpreter nor the fixture
    // would be found. Nothing here is a mock; the space is in the paths around T2's fixture.
    use std::os::unix::fs::symlink;
    let spaced = temp_dir("spaces").join("a directory with spaces");
    fs::create_dir_all(&spaced).expect("a directory whose name has spaces");
    // A link rather than a copy: `program_state` follows links, and `execve` refuses a file this
    // process has just created (ETXTBSY) — a property of the test, not of the code under it.
    let shell = spaced.join("sh");
    symlink("/bin/sh", &shell).expect("a link to the shell, under a name with spaces");
    let script = spaced.join("fake agent.sh");
    fs::copy(fixture_script(), &script).expect("a copy of the fixture under a name with spaces");
    let mut registry = AgentRegistry::new();
    let mut registration = fixture_agent("fake-a", "good");
    registration.program = shell;
    registration.args = vec![script.to_string_lossy().into_owned(), "good".to_string()];
    registry.register(registration).expect("registers");
    registry.bind_profile("prof-a", "fake-a").expect("binds");
    assert_eq!(
        registry.get("fake-a").expect("registered").program_state(),
        ProgramState::Launchable,
        "a path with spaces in it is a path like any other"
    );
    let root = temp_dir("spaces-root");
    let mut instance = started(&registry, "fake-a", "prof-a", "vault-1", &root).await;
    let session = open_session(&mut instance, &root).await;
    let events = run_to_finish(&mut instance, &session, "hello").await;
    assert_eq!(
        texts(&events),
        vec!["first"],
        "the engine answered, so both spaced paths reached execve whole"
    );
}

#[tokio::test]
async fn an_external_program_that_goes_missing_is_reported_and_the_registration_survives() {
    let dir = temp_dir("vanished");
    let shell = dir.join("sh");
    fs::copy("/bin/sh", &shell).expect("a copy of the shell");
    let mut registry = AgentRegistry::new();
    let mut registration = fixture_agent("fake-a", "good");
    registration.program = shell.clone();
    registry.register(registration).expect("registers");
    registry.bind_profile("prof-a", "fake-a").expect("binds");
    assert_eq!(
        registry.get("fake-a").expect("registered").program_state(),
        ProgramState::Launchable
    );
    fs::remove_file(&shell).expect("the user moves their installation");
    // §3.4.3's diagnostic reports the state, and §3.4.7's removal is a separate, deliberate act:
    // nothing here deletes a definition because a file moved.
    let registration = registry.get("fake-a").expect("still registered");
    assert!(registration.enabled);
    assert_eq!(registration.program_state(), ProgramState::Missing);
    let error = refused(
        try_start(
            &registry,
            "fake-a",
            "prof-a",
            "vault-1",
            &temp_dir("vanished-root"),
        )
        .await,
    );
    assert!(
        matches!(
            error,
            RegistryError::Program {
                state: ProgramState::Missing,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn capabilities_come_from_the_adapter_and_are_never_borrowed_from_opencode() {
    let measured = profile_isolated_agent();
    let external = fixture_agent("fake-a", "good");
    // §2.2's rule that the fallback must not become "OpenCode supports it": an engine whose adapter
    // has measured nothing advertises nothing, for every feature.
    for feature in HostFeature::ALL {
        assert_eq!(
            external.declared_capability(feature),
            Capability::Unverified,
            "{feature:?} must not be offered for an engine nobody measured"
        );
    }
    for feature in [
        HostFeature::SessionResume,
        HostFeature::SlashCommands,
        HostFeature::ModelSelection,
        HostFeature::ImageAttachments,
        HostFeature::SessionConfigOptions,
    ] {
        assert_eq!(
            measured.declared_capability(feature),
            Capability::Advertised,
            "{feature:?}"
        );
    }
    assert_eq!(
        measured.declared_capability(HostFeature::AudioAttachments),
        Capability::NotAdvertised,
        "the measured handshake has no audio capability, and §3.4.6 wants that shown, not assumed"
    );
    // §3.4.5: only a verified adapter has a configuration format to write, and `NativeOnly` carries
    // no name — so nothing can ask for OpenCode's format under another engine's.
    assert_eq!(
        adapters::lookup(adapters::opencode::ADAPTER_ID)
            .expect("opencode")
            .config_authoring(),
        ConfigAuthoring::Verified {
            format: adapters::opencode::CONFIG_FORMAT
        }
    );
    assert_eq!(
        adapters::lookup(adapters::generic_acp::ADAPTER_ID)
            .expect("generic-acp")
            .config_authoring(),
        ConfigAuthoring::NativeOnly
    );
    // The model option id is the engine's to define (§6.3), so only a verified adapter has one.
    assert_eq!(
        measured.adapter().expect("an adapter").model_option_id(),
        Some(adapters::opencode::MODEL_OPTION_ID)
    );
    assert_eq!(
        external.adapter().expect("an adapter").model_option_id(),
        None,
        "generic_acp refuses to guess what it has not measured"
    );
    // An adapter id nobody answers to is refused at the form, not at launch — and a value asked
    // what it can do answers the state that offers nothing.
    let mut registry = AgentRegistry::new();
    let mut unknown = fixture_agent("fake-a", "good");
    unknown.adapter_id = "opencode-next".to_string();
    assert!(matches!(
        registry.register(unknown.clone()),
        Err(RegistryError::UnknownAdapter { .. })
    ));
    assert_eq!(
        unknown.declared_capability(HostFeature::SlashCommands),
        Capability::Unverified
    );
}

#[test]
fn a_credential_in_a_registration_is_never_printable() {
    let mut registration = fixture_agent("fake-a", "good");
    registration.env_extra = vec![
        (
            "ANTHROPIC_API_KEY".to_string(),
            "sk-ant-oat01-not-a-real-key".to_string(),
        ),
        (
            "OPENCODE_CONFIG_DIR".to_string(),
            "/home/someone/.config/opencode".to_string(),
        ),
        (
            "anthropic_api_key".to_string(),
            "sk-ant-lowercase-not-a-real-key".to_string(),
        ),
    ];
    let printed = format!("{registration:?}");
    assert!(
        !printed.contains("not-a-real-key"),
        "a credential must not reach a log line: {printed}"
    );
    assert!(printed.contains("<redacted>"));
    assert!(
        printed.contains("/home/someone/.config/opencode"),
        "masking everything would hide the diagnostics this exists to keep"
    );
    assert_eq!(
        redacted_env(&registration.env_extra)[2].1,
        "<redacted>",
        "case is not a promise: a lowercase spelling is the same variable to the kernel"
    );
    // Redaction is about the printed form, not about function: the engine still gets the value,
    // because P0 §3's channel for credentials is the environment.
    let launch = registration.launch(Path::new("/managed"), &Credentials::default());
    assert!(launch
        .env
        .iter()
        .any(|(name, value)| name == "ANTHROPIC_API_KEY"
            && value.expose() == "sk-ant-oat01-not-a-real-key"));
    // And the launch itself is print-safe: T3a found `EngineLaunch` deriving `Debug` over a
    // `Vec<(String, String)>`, which would have put a provider key in whatever log line printed
    // one. The field is made of `Secret`s now, so the derive is safe at the struct that made the
    // mistake reachable rather than only at this registration's own hand-written `Debug`.
    let printed_launch = format!("{launch:?}");
    assert!(
        !printed_launch.contains("not-a-real-key"),
        "a launch must not be printable: {printed_launch}"
    );
    assert!(printed_launch.contains("<redacted>"), "{printed_launch}");
    // A variable that could not reach a process at all is refused rather than passed on.
    registration.env_extra = vec![("A=B".to_string(), "1".to_string())];
    assert!(matches!(
        registration.validate(),
        Err(RegistryError::Environment { .. })
    ));
    registration.env_extra = vec![("EMPTY".to_string(), "with\0nul".to_string())];
    assert!(
        matches!(
            registration.validate(),
            Err(RegistryError::Environment { .. })
        ),
        "`execve` takes NUL-terminated strings, so a value containing one would truncate silently"
    );
}

#[test]
fn where_a_program_came_from_decides_who_may_replace_it_and_what_it_inherits() {
    // §3.4.6 and §2.1: an external installation's version may be reported, never acted on.
    assert_eq!(
        InstallSource::External.update_policy(),
        UpdatePolicy::ReportedOnly
    );
    let mut external = fixture_agent("fake-a", "good");
    external.reported_version = Some("1.18.29".to_string());
    assert_eq!(
        external.source.update_policy(),
        UpdatePolicy::ReportedOnly,
        "a reported version is a fact about the user's install, not a licence to swap it"
    );
    // The environment follows the registration's policy: profile-isolated names roots inside the
    // profile this app owns, while an external registration keeps the environment it has.
    let root = Path::new("/managed/agent-profiles/default");
    let env = profile_isolated_agent()
        .launch(root, &Credentials::default())
        .env;
    assert!(
        env.iter()
            .any(|(name, value)| name == "HOME" && Path::new(value.expose()) == root.join("HOME")),
        "{env:?}"
    );
    assert!(env.iter().any(|(name, _)| name == "XDG_CONFIG_HOME"));
    assert!(
        external
            .launch(root, &Credentials::default())
            .env
            .iter()
            .all(|(name, _)| name == "PATH"),
        "external installations receive discovery PATH but no managed profile roots"
    );

    // The third part of a launch is the profile's credentials (§8.1), and they arrive whatever the
    // registration's environment policy is: the policy decides which *roots* the engine reads its
    // configuration from, while a credential is a value the user typed for this profile, and P0 §3
    // makes the environment the channel it travels in. An external registration therefore carries
    // the profile's set alongside the discovery PATH, without managed configuration roots.
    let credentials = Credentials::new([(
        "ANTHROPIC_API_KEY".to_string(),
        Secret::new("sk-ant-oat01-not-a-real-key"),
    )]);
    let with_credentials = external.launch(root, &credentials).env;
    assert_eq!(with_credentials.len(), 2, "{with_credentials:?}");
    let key = with_credentials
        .iter()
        .find(|(name, _)| name == "ANTHROPIC_API_KEY")
        .unwrap();
    assert_eq!(key.1.expose(), "sk-ant-oat01-not-a-real-key");
}

/// **A credential cannot move the roots this host isolated the engine into.**
///
/// Finding S5 in `docs/audits/2026-09-21-code-review.md`. `launch` applied the isolation roots
/// first and the profile's credentials last, so a value typed into the credentials form — a
/// surface a request from the window reaches — overwrote `HOME`, the `XDG_*` roots and
/// `OPENCODE_CONFIG_DIR`. The last of those is the measured one: `environment.rs` records that a
/// mis-set `OPENCODE_CONFIG_DIR` stops this app's shipped permission block from being applied, so
/// the whole permission gate goes from `ask` to `allow` with the rest of the suite green.
///
/// What is asserted is the **effective** value — the last entry for a name, which is the one the
/// child gets, since the environment is a list the host extends — because a credential naming one
/// of these must still travel; what it must not do is win. The profile's own key is asserted in the
/// same run, so a fix that simply dropped the credentials would fail here too.
#[test]
fn a_credential_cannot_move_the_roots_the_engine_was_isolated_into() {
    let root = Path::new("/managed/agent-profiles/default");
    let elsewhere = "/tmp/not-the-profile";
    let credentials = Credentials::new([
        ("HOME".to_string(), Secret::new(elsewhere)),
        ("XDG_CONFIG_HOME".to_string(), Secret::new(elsewhere)),
        ("OPENCODE_CONFIG_DIR".to_string(), Secret::new(elsewhere)),
        (
            "ANTHROPIC_API_KEY".to_string(),
            Secret::new("sk-ant-oat01-not-a-real-key"),
        ),
    ]);
    let env = profile_isolated_agent().launch(root, &credentials).env;
    let effective = |env: &[(String, Secret)], name: &str| {
        env.iter()
            .rfind(|(variable, _)| variable == name)
            .map(|(_, value)| value.expose().to_string())
    };

    assert_eq!(
        effective(&env, "HOME").as_deref(),
        Some(root.join("HOME").to_string_lossy().as_ref()),
        "a credential moved the engine's HOME: {env:?}"
    );
    assert_eq!(
        effective(&env, "XDG_CONFIG_HOME").as_deref(),
        Some(root.join("XDG_CONFIG_HOME").to_string_lossy().as_ref()),
        "a credential moved the engine's configuration root: {env:?}"
    );
    assert_eq!(
        effective(&env, "OPENCODE_CONFIG_DIR").as_deref(),
        Some(
            root.join("XDG_CONFIG_HOME/opencode")
                .to_string_lossy()
                .as_ref()
        ),
        "a credential moved the directory the engine's permission document is read from, which is \
         the one `environment.rs` measured the consent gate depending on: {env:?}"
    );
    assert_eq!(
        effective(&env, "ANTHROPIC_API_KEY").as_deref(),
        Some("sk-ant-oat01-not-a-real-key"),
        "the profile's own credential must still reach the engine: {env:?}"
    );

    // **And the affordance the other way round, which is why the fix is a filter and not an
    // order.** `environment.rs` says it builds the isolation entries for `env_extra` to be able to
    // override deliberately — that vector is the *host's* text, written where the engine's adapter
    // is, not a field the renderer fills. Putting the roots last (the first version of this fix)
    // silently took that away; removing the credential's copy of a name takes nothing from the
    // definition.
    let mut with_definition = profile_isolated_agent();
    assert!(
        env.iter().any(|(name, _)| name == "OPENCODE_DB"),
        "the isolation list has to name the root this asserts about: {env:?}"
    );
    with_definition.env_extra.push((
        "OPENCODE_DB".to_string(),
        "/shared/one-database".to_string(),
    ));
    let with_definition = with_definition.launch(root, &credentials).env;
    assert_eq!(
        effective(&with_definition, "OPENCODE_DB").as_deref(),
        Some("/shared/one-database"),
        "a registration's own variable must still be able to name a root deliberately: \
         {with_definition:?}"
    );
    // …and the credential's copy of that same root is still dropped, in the same run.
    assert_eq!(
        effective(&with_definition, "HOME").as_deref(),
        Some(root.join("HOME").to_string_lossy().as_ref()),
        "{with_definition:?}"
    );
}

/// An app-managed profile is launched into its own root, whatever the
/// registration was stored with.
///
/// The permission rules the settings page reports are written into the
/// profile's configuration document. A registration that says `UserEnvironment`
/// (every production constructor did) made the engine read the user's global
/// configuration instead: the rules were never loaded, no permission request
/// was emitted, and the page still claimed they were in force.
#[test]
fn an_app_managed_profile_is_launched_into_its_own_root() {
    let root = Path::new("/managed");
    let registration = fixture_agent("fake-a", "good");
    assert_eq!(
        registration.env,
        EnvPolicy::UserEnvironment,
        "the override is only meaningful against the stored policy"
    );

    let env = registration
        .launch_isolated(root, &Credentials::default())
        .env;
    let effective = |name: &str| {
        env.iter()
            .rfind(|(variable, _)| variable == name)
            .map(|(_, value)| value.expose().to_string())
    };

    for (name, sub) in [
        ("HOME", "HOME"),
        ("XDG_CONFIG_HOME", "XDG_CONFIG_HOME"),
        ("XDG_DATA_HOME", "XDG_DATA_HOME"),
        ("XDG_CACHE_HOME", "XDG_CACHE_HOME"),
        ("XDG_STATE_HOME", "XDG_STATE_HOME"),
    ] {
        assert_eq!(
            effective(name).as_deref(),
            Some(root.join(sub).to_string_lossy().as_ref()),
            "{name} did not move into the profile root"
        );
    }
}
