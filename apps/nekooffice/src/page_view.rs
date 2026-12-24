//! Route/bootstrap page descriptors extracted from `app.rs` to keep the
//! product props seam within its line budget; behavior is unchanged.

use crate::command::{CommandError, DispatchError};
use crate::route::{RouteError, RouteRegistry};

#[derive(Clone, PartialEq)]
pub(crate) struct BootstrapPage {
    pub(crate) key: String,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) error: Option<String>,
    pub(crate) test_id: String,
}

fn describe_route_error(error: &RouteError) -> String {
    match error {
        RouteError::DuplicateRoute(id) => format!("Duplicate route: {id}"),
        RouteError::UnknownRoute(id) => format!("Unknown route: {id}"),
    }
}

pub(crate) fn describe_dispatch_error(error: &DispatchError) -> String {
    match error {
        DispatchError::Command(CommandError::DuplicateCommand(id)) => {
            format!("Duplicate command: {id}")
        }
        DispatchError::Command(CommandError::UnknownCommand(id)) => {
            format!("Unknown command: {id}")
        }
        DispatchError::Route(error) => describe_route_error(error),
    }
}

pub(crate) fn resolved_page(routes: &RouteRegistry, route_id: &str) -> BootstrapPage {
    match routes.resolve(route_id) {
        Ok(spec) => BootstrapPage {
            key: format!("route:{}", spec.id),
            title: spec.title.to_owned(),
            body: spec.placeholder.to_owned(),
            error: None,
            test_id: format!("page-{}", spec.id.rsplit('.').next().unwrap_or(spec.id)),
        },
        Err(error) => BootstrapPage {
            key: format!("error:{route_id}"),
            title: "Route error".to_owned(),
            body: String::new(),
            error: Some(describe_route_error(&error)),
            test_id: "page-error".to_owned(),
        },
    }
}
