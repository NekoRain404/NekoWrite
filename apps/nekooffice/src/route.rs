//! Fixed product routes and their registry. Only the two NKO-100 bootstrap
//! pages exist; duplicate and unknown IDs are explicit errors.

pub const HOME_ROUTE_ID: &str = "app.page.home";
pub const TEMPLATES_ROUTE_ID: &str = "app.page.templates";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub placeholder: &'static str,
}

impl RouteSpec {
    pub const fn new(id: &'static str, title: &'static str, placeholder: &'static str) -> Self {
        Self {
            id,
            title,
            placeholder,
        }
    }
}

pub const HOME_ROUTE: RouteSpec = RouteSpec::new(
    HOME_ROUTE_ID,
    "Home",
    "NKO-100 bootstrap placeholder for Home — the NKO-101 Home shell is not wired yet.",
);
pub const TEMPLATES_ROUTE: RouteSpec = RouteSpec::new(
    TEMPLATES_ROUTE_ID,
    "Templates",
    "NKO-100 bootstrap placeholder for Templates — the NKO-101 Templates shell is not wired yet.",
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    DuplicateRoute(String),
    UnknownRoute(String),
}

#[derive(Debug, Clone, Default)]
pub struct RouteRegistry {
    routes: Vec<RouteSpec>,
}

impl RouteRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bootstrap() -> Self {
        let mut registry = Self::new();
        for route in [HOME_ROUTE, TEMPLATES_ROUTE] {
            registry
                .register(route)
                .expect("bootstrap route IDs must be unique");
        }
        registry
    }

    pub fn register(&mut self, route: RouteSpec) -> Result<(), RouteError> {
        if self.routes.iter().any(|existing| existing.id == route.id) {
            return Err(RouteError::DuplicateRoute(route.id.to_owned()));
        }
        self.routes.push(route);
        Ok(())
    }

    pub fn resolve(&self, id: &str) -> Result<&RouteSpec, RouteError> {
        self.routes
            .iter()
            .find(|route| route.id == id)
            .ok_or_else(|| RouteError::UnknownRoute(id.to_owned()))
    }

    pub fn routes(&self) -> &[RouteSpec] {
        &self.routes
    }
}
