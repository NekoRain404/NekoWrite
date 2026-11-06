//! OpenCode: a verified adapter for a user-installed OpenCode ACP engine.
//!
//! Every fact in this file is about one measured engine version, and each one
//! names where it was measured. §3.4 forbids the rest of the app from branching
//! on the name `opencode`; this file is the one place where the name is allowed
//! to appear, together with `generic_acp.rs`, and a caller that needs to know
//! something asks through [`AgentAdapter`] instead.

use super::{AgentAdapter, Capability, ConfigAuthoring, HostFeature, HttpApi};

/// The adapter id a registration names to reach this file.
pub const ADAPTER_ID: &str = "opencode";

/// The registration id and display name discovery uses for this engine.
///
/// An agent id is an identity that travels in every envelope (§6.2), while an adapter id names
/// code. They coincide for the discovered OpenCode preset, but a user may register the same
/// engine under an id of their own; the adapter is reached through [`ADAPTER_ID`] either way.
pub const AGENT_ID: &str = "opencode";

/// What discovery calls this engine before the user renames it.
pub const DISPLAY_NAME: &str = "OpenCode";

/// The invocation shared by discovery's OpenCode preset and a hand-written registration.
pub const LAUNCH_ARGS: [&str; 1] = ["acp"];

/// The configuration format this adapter owns (§3.4.5).
///
/// Named rather than implied: an engine with no verified adapter must not have
/// its configuration written in this format, and the only way to state that in
/// code is for the format to have a name that a caller has to produce.
pub const CONFIG_FORMAT: &str = "opencode-jsonc";

/// The session config option that selects the model.
///
/// Measured in P0 §2.3, which switched models mid-session through an option with
/// this id. It is a *hint* for a UI that must say something before the engine's
/// own list arrives: the authoritative list comes back with `session/new` and
/// again with every `session/set_config_option`, and §6.3 is explicit that the
/// option ids are the engine's to define.
pub const MODEL_OPTION_ID: &str = "model";

/// The pinned engine's own HTTP surface, read out of the artifact rather than guessed.
///
/// `opencode acp` does not only speak ACP on stdin: the handler starts the engine's own server
/// first (`Server.listen` in the `acp` command's handler) and the ACP agent talks to *that* over
/// `http://127.0.0.1:<port>`. The port comes from `--port` when it is given and from the kernel
/// otherwise, which is why this host passes it.
///
/// The three routes are the engine's own, taken from the artifact's route table and its generated
/// OpenAPI document (`GET /doc`, served by the same process): `v2.permission.saved.list` —
/// "Retrieve saved permissions, optionally filtered by project" — and `v2.permission.saved.remove`
/// — "Remove a saved permission by ID". Its own settings page reads them through the same client
/// (`client.v2.permission.saved.list({projectID})`), which is the corroboration that they are the
/// supported path and not an internal one.
///
/// **What a removal removes**, measured against 1.18.29: the row in the engine's own `permission`
/// table keyed by `(project_id, action, resource)`. The engine then evaluates its rules without
/// it, so the next tool call that matched the grant is asked about again — in the same process,
/// with no restart. That is the whole reason this app offers the route: without it, one
/// `Always allow` outlives every session the user will ever open in this profile (§5 of
/// `permission-configured.md`) and nothing in this app could take it back.
pub const HTTP_API: HttpApi = HttpApi {
    port_flag: "--port",
    saved_permissions: "/api/permission/saved",
    saved_permission: "/api/permission/saved",
};

pub struct OpenCode;

pub static OPENCODE: OpenCode = OpenCode;

impl AgentAdapter for OpenCode {
    fn id(&self) -> &'static str {
        ADAPTER_ID
    }

    /// The claims below are read off P0's measurements of the pinned artifact.
    /// The handshake ones are the response the fixture carries verbatim (P0
    /// §2.1, `tests/fixtures/agent/fake_agent.sh`); the rest name their own
    /// section. The match is exhaustive on purpose: adding a feature to
    /// [`HostFeature`] fails to compile until someone decides what this engine
    /// does about it, which is the only reliable way to keep a capability list
    /// from silently defaulting to "yes".
    fn declared_capability(&self, feature: HostFeature) -> Capability {
        match feature {
            // `agentCapabilities.loadSession` and `sessionCapabilities.resume`,
            // both advertised in the measured handshake.
            HostFeature::SessionResume => Capability::Advertised,
            // The same measured handshake carries `"sessionCapabilities":
            // {"close":{},"fork":{},"list":{},"resume":{}}` — the fixture at
            // `tests/fixtures/agent/fake_agent.sh:22` is that handshake verbatim, and P0 §2.1
            // makes it the real engine's own answer. Four sub-objects, all present, which per the
            // schema is how an engine advertises each one (`{}` means supported; omitted means
            // not).
            HostFeature::SessionList => Capability::Advertised,
            HostFeature::SessionResumeWithoutHistory => Capability::Advertised,
            HostFeature::SessionClose => Capability::Advertised,
            HostFeature::SessionFork => Capability::Advertised,
            // `available_commands_update`, measured arriving unasked on
            // `session/new` (P0 §2.2).
            HostFeature::SlashCommands => Capability::Advertised,
            // P0 §2.3: switching by option id works mid-session.
            HostFeature::ModelSelection => Capability::Advertised,
            // `promptCapabilities.image`, advertised in the measured handshake.
            HostFeature::ImageAttachments => Capability::Advertised,
            // `promptCapabilities.embeddedContext`, advertised in the same
            // measured handshake (P0 §2.1).
            HostFeature::EmbeddedContext => Capability::Advertised,
            // `configOptions` measured in the `session/new` response.
            HostFeature::SessionConfigOptions => Capability::Advertised,
            // The same handshake advertises `promptCapabilities` with
            // `embeddedContext` and `image` — and no `audio`. §3.4.6 asks for the
            // specific limitation, so this is the state that renders one instead
            // of offering an attachment the engine will refuse.
            HostFeature::AudioAttachments => Capability::NotAdvertised,
        }
    }

    fn config_authoring(&self) -> ConfigAuthoring {
        ConfigAuthoring::Verified {
            format: CONFIG_FORMAT,
        }
    }

    fn model_option_id(&self) -> Option<&'static str> {
        Some(MODEL_OPTION_ID)
    }

    fn http_api(&self) -> Option<HttpApi> {
        Some(HTTP_API)
    }
}
