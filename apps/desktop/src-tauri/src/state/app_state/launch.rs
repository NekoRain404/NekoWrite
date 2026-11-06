//! The sentences a start refusal is written in.
//!
//! A module of its own because the text moves with what the surface reading it needs to say, and
//! not with how a session is composed. The program itself belongs to a registration: this app
//! ships no engine and resolves none, so there is no launch path here.

use crate::agent_runtime::profile::ProfileError;
use crate::agent_runtime::registry::RegistryError;

/// Why a start was refused, in the words of the thing that refused it.
/// `pub(super)` rather than private because the reader is a sibling: the start path in
/// [`super::agent`] is the one place a start failure becomes a sentence, and `super` is the
/// narrowest scope that holds both ends of that.
pub(super) fn start_refusal(error: &RegistryError) -> String {
    match error {
        RegistryError::Program { program, state } => {
            format!(
                "the agent's program is not launchable: {} ({state:?})",
                program.display()
            )
        }
        RegistryError::Disabled { agent_id } => {
            format!("the registered ACP engine {agent_id} is switched off")
        }
        RegistryError::ProfileUnbound {
            profile_id,
            agent_id,
            owner,
        } => match owner {
            Some(owner) => {
                format!("the profile {profile_id} belongs to {owner}, not to {agent_id}")
            }
            None => format!("no profile {profile_id} is bound to {agent_id}"),
        },
        RegistryError::AlreadyRunning { agent_id, epoch } => {
            format!("an engine for {agent_id} is already running in this vault ({epoch})")
        }
        RegistryError::LaunchFailed { agent_id, error } => {
            format!(
                "{agent_id} could not be started: {}",
                error.failure_message()
            )
        }
        RegistryError::UnknownAgent { agent_id } => {
            format!("no ACP engine named {agent_id} is registered")
        }
        RegistryError::Id { field, value } => {
            format!("{value} cannot be used as {field}: it is not a name this app accepts")
        }
        RegistryError::Argument { index } => {
            format!("argument {index} of the agent's command line cannot be passed to a process")
        }
        RegistryError::Environment { name } => {
            format!("the environment variable {name} cannot be passed to a process")
        }
        RegistryError::UnknownAdapter { adapter_id } => {
            format!("no verified adapter for the engine {adapter_id}")
        }
        RegistryError::DuplicateAgent { agent_id } => format!("{agent_id} is registered twice"),
        RegistryError::InstanceRunning { agent_id, epoch } => {
            format!("{agent_id} still has a running engine ({epoch})")
        }
        RegistryError::IsDefault { agent_id } => {
            format!("{agent_id} is the default ACP engine and cannot be switched off")
        }
    }
}

/// Why the profile could not be opened.
/// `pub(super)` for the same reason [`start_refusal`] is: the start path in [`super::agent`] is
/// the one reader, and `super` is the narrowest scope that holds both.
pub(super) fn profile_refusal(error: &ProfileError) -> String {
    match error {
        ProfileError::AgentMismatch {
            profile_id, bound, ..
        } => format!("the profile {profile_id} was created for {bound}, not for this agent"),
        ProfileError::Unreadable { path, message } => {
            format!(
                "the profile record {} cannot be read: {message}",
                path.display()
            )
        }
        ProfileError::ReadOnly => {
            "this profile follows the user's own configuration and is not written by the app"
                .to_string()
        }
        other => format!("the agent profile could not be opened: {other:?}"),
    }
}
