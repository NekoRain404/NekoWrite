//! Fixed navigation commands for the two NKO-100 bootstrap routes. Command
//! registration and resolution reject duplicates and unknown IDs with Result.

use crate::route::{HOME_ROUTE_ID, RouteError, RouteRegistry, RouteSpec, TEMPLATES_ROUTE_ID};

pub const SHOW_HOME_COMMAND_ID: &str = "app.show_home";
pub const SHOW_TEMPLATES_COMMAND_ID: &str = "app.show_templates";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: &'static str,
    pub route_id: &'static str,
}

impl CommandSpec {
    pub const fn new(id: &'static str, route_id: &'static str) -> Self {
        Self { id, route_id }
    }
}

pub const SHOW_HOME_COMMAND: CommandSpec = CommandSpec::new(SHOW_HOME_COMMAND_ID, HOME_ROUTE_ID);
pub const SHOW_TEMPLATES_COMMAND: CommandSpec =
    CommandSpec::new(SHOW_TEMPLATES_COMMAND_ID, TEMPLATES_ROUTE_ID);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    DuplicateCommand(String),
    UnknownCommand(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchError {
    Command(CommandError),
    Route(RouteError),
}

#[derive(Debug, Clone, Default)]
pub struct CommandRegistry {
    commands: Vec<CommandSpec>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bootstrap() -> Self {
        let mut registry = Self::new();
        for command in [SHOW_HOME_COMMAND, SHOW_TEMPLATES_COMMAND] {
            registry
                .register(command)
                .expect("bootstrap command IDs must be unique");
        }
        registry
    }

    pub fn register(&mut self, command: CommandSpec) -> Result<(), CommandError> {
        if self
            .commands
            .iter()
            .any(|existing| existing.id == command.id)
        {
            return Err(CommandError::DuplicateCommand(command.id.to_owned()));
        }
        self.commands.push(command);
        Ok(())
    }

    pub fn resolve(&self, id: &str) -> Result<&CommandSpec, CommandError> {
        self.commands
            .iter()
            .find(|command| command.id == id)
            .ok_or_else(|| CommandError::UnknownCommand(id.to_owned()))
    }

    pub fn resolve_route<'a>(
        &'a self,
        routes: &'a RouteRegistry,
        id: &str,
    ) -> Result<&'a RouteSpec, DispatchError> {
        let command = self.resolve(id).map_err(DispatchError::Command)?;
        routes
            .resolve(command.route_id)
            .map_err(DispatchError::Route)
    }

    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }
}
