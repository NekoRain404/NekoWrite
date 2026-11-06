//! The agent runtime: the process that runs the engine, the ACP connection to
//! it, and the host's own events for what it does.
//!
//! Layering, so that a change has one place to land:
//!
//! - [`process`] — the launch itself: the CA bundle of P0 §2.4, a bound on the
//!   frames the engine may send, and the stderr sample. Spawning, the process
//!   group and its teardown belong to the ACP SDK's transport (see that module
//!   for why).
//! - [`environment`] — the environment that launch carries: the roots a
//!   profile-isolated engine is handed, and the variables it may not let an
//!   inherited environment decide. Its own module because it is a *record* as
//!   much as a function — what is closed, what is left open, and how each was
//!   measured against the pinned engine.
//! - [`acp_transport`] — the ACP connection itself: the SDK's client, our own
//!   per-call timeouts, and the failure classification the SDK cannot do.
//! - [`session`] — sessions: which engine session the host knows about.
//! - [`runs`] — runs: one generation, and the single ending it is allowed.
//! - [`capabilities`] — §3.4's capability row: the installation's declaration joined to
//!   what the handshake and the session response actually reported. It is its own module
//!   because the join is the *whole* of it — neither half may be answered from here.
//! - [`events`] — the host envelope and failure vocabulary: the one place
//!   protocol frames become the app's language, including what went wrong.
//! - [`fs_capability`] — the client's file-system capability: a write the engine
//!   delegates meets this app's own write path — its path confinement, write
//!   lock, read-only refusal and history snapshot — and it is not a gate on the
//!   writes the engine makes itself (P0 §7's preamble measured one that never
//!   asked us).
//! - [`live_notes`] — the direction the fs capability cannot reach on its own:
//!   asking a WINDOW what a note holds right now, so that a read serves the
//!   buffer the user is typing into instead of the disk. It is its own module
//!   because it is a port with two ends — the table the runtime asks through and
//!   the window side whoever owns the IPC surface implements — and because the
//!   value it carries is the one `fs/read_text_file` and the edit-conflict
//!   baseline must agree about.
//! - [`driver`] — the one task that reads what the engine sends: both of a
//!   runtime's streams, into the snapshot store and the permission table.
//! - [`snapshot`] — §6.2's bounded replay: what a window that mounts late is
//!   given, and the little state the view draws from it.
//! - [`usage`] — what a turn's usage is: the counters the engine sent, each
//!   standing alone. Its own module because P0 §6.3 measured that field set
//!   changing, and the schema's `Usage` — three non-optional counts — cannot
//!   carry a partial object while the window has to be able to render one.
//! - [`config_edit`] — the document layer: a JSONC edit that keeps the fields
//!   it did not name, and the revision it was made against.
//! - [`registry`] — the agent *definitions*: which user-installed engines may be
//!   started, and with what identity. This app ships no engine binary and does
//!   not replace one it did not install, so a registration's program is always
//!   the user's own.
//! - [`profile`] — §8.1's configuration mode: the directory a profile's files
//!   live in, the roots the engine is told about, and which values may never be
//!   printed. Kept apart from [`config_edit`], which is the document layer: a
//!   profile is a *place*, and the JSONC splice is what may be written in one.
//! - [`secret`] — the one value that may never be printed. It is its own module
//!   because both the launch environment ([`process`]) and the profile
//!   ([`profile`]) hold one, and a type either of them owned would make one
//!   depend on the other.
//!
//! Nothing here knows about Tauri or the IPC surface: `commands/agent.rs` (T4)
//! wires this to the frontend, which is why the module can be tested against a
//! fake engine with no window in sight.
//!
//! The submodules are `pub` rather than private-with-re-exports, which is the
//! one place this tree deliberately differs from the rest of the crate. The
//! callers that made it so address them *by path* and cannot all be changed to
//! use a shorter name: `commands/agent.rs` reaches
//! `agent_runtime::permissions::…` for the table it answers through and names
//! `driver`/`snapshot` for the two halves of the session IPC, and the
//! integration tests under `tests/` — which is where the runtime is exercised
//! against a real child process — declare their imports as
//! `nekowite_lib::agent_runtime::registry::…` and so on. Only the modules those
//! callers name are public: the transport, the launch environment and the run
//! dispatcher stay behind the re-exports below, which are what the rest of the
//! crate should prefer.

pub mod adapters;
pub mod attachments;
pub mod capabilities;
pub mod catalogue;
pub mod config_edit;
pub mod discovery;
pub mod driver;
pub mod events;
pub mod fs_capability;
pub mod live_notes;
pub mod permission_grants;
pub mod permissions;
pub mod profile;
pub mod recovery;
pub mod registry;
pub mod secret;
pub mod session;
pub mod skills;
pub mod snapshot;
pub mod usage;

mod acp_transport;
mod environment;
mod process;
mod runs;

pub use acp_transport::{EngineConnection, EngineEvents, PermissionRequest};
pub use environment::isolated_profile_env;
pub use events::{
    AgentEventEnvelope, AgentEventKind, AgentFailureCode, AgentIdentity, TransportError,
};
pub use fs_capability::{
    client_capabilities, slice_lines, ChangeRecord, FsCapability, FsRequest, VaultFiles,
};
pub use live_notes::{
    LiveNote, LiveNoteAnswer, LiveNoteAnswerPayload, LiveNoteQuestion, LiveNoteRefusal,
    LiveNoteReply, LiveNoteTable, LiveNoteWindows, LiveNotes, LIVE_NOTE_ANSWER_CHANNEL,
    LIVE_NOTE_ATTACH_CHANNEL, LIVE_NOTE_BOUND, LIVE_NOTE_REQUEST_CHANNEL,
};
pub use permission_grants::{EngineHttp, GrantsReadout, SavedGrant};
pub(crate) use process::signal_group;
pub use process::{env_pairs, EngineLaunch, SYSTEM_CA_BUNDLE};
pub use recovery::{Baseline, Recovery, RecoveryOutcome, RecoveryPlan, RecoveryRefusal};
pub use session::{
    AgentRuntime, AgentRuntimeEvents, RuntimeEvent, SessionError, SessionInfo, INITIALIZE_BOUND,
};
