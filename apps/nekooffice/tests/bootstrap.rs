//! NKO-100 bootstrap regressions: explicit route/command IDs, duplicate and
//! unknown rejection, and the real Headless NSH root/window path.

use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::command::{
    CommandError, CommandRegistry, CommandSpec, DispatchError, SHOW_HOME_COMMAND_ID,
    SHOW_TEMPLATES_COMMAND_ID,
};
use nekooffice_app::route::{
    HOME_ROUTE_ID, RouteError, RouteRegistry, RouteSpec, TEMPLATES_ROUTE_ID,
};
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

struct NoProbe;

impl RootProbe for NoProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start_headless() -> Result<Headless, String> {
    let props = AppProps::new(StartupPlan::empty(), Arc::new(NoProbe));
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

#[test]
fn route_registry_enumerates_fixed_ids_and_rejects_unknown() {
    let registry = RouteRegistry::bootstrap();
    let ids: Vec<&str> = registry.routes().iter().map(|route| route.id).collect();
    assert_eq!(ids, vec![HOME_ROUTE_ID, TEMPLATES_ROUTE_ID]);
    assert_eq!(ids, vec!["app.page.home", "app.page.templates"]);
    assert_ne!(HOME_ROUTE_ID, TEMPLATES_ROUTE_ID);
    assert_eq!(
        registry
            .routes()
            .iter()
            .map(|route| route.title)
            .collect::<Vec<_>>(),
        vec!["Home", "Templates"]
    );
    assert_eq!(
        registry.resolve(HOME_ROUTE_ID).map(|route| route.id),
        Ok(HOME_ROUTE_ID)
    );
    assert_eq!(
        registry.resolve(TEMPLATES_ROUTE_ID).map(|route| route.id),
        Ok(TEMPLATES_ROUTE_ID)
    );
    assert_eq!(
        registry.resolve("app.page.unknown"),
        Err(RouteError::UnknownRoute("app.page.unknown".to_owned()))
    );
}

#[test]
fn route_registry_rejects_duplicate_id() {
    let mut duplicate = RouteRegistry::bootstrap();
    assert_eq!(
        duplicate.register(RouteSpec::new(HOME_ROUTE_ID, "Duplicate Home", "duplicate",)),
        Err(RouteError::DuplicateRoute(HOME_ROUTE_ID.to_owned()))
    );
    assert_eq!(duplicate.routes().len(), 2);
}

#[test]
fn command_registry_enumerates_fixed_ids_and_rejects_unknown() {
    let registry = CommandRegistry::bootstrap();
    let entries: Vec<(&str, &str)> = registry
        .commands()
        .iter()
        .map(|command| (command.id, command.route_id))
        .collect();
    assert_eq!(
        entries,
        vec![
            (SHOW_HOME_COMMAND_ID, HOME_ROUTE_ID),
            (SHOW_TEMPLATES_COMMAND_ID, TEMPLATES_ROUTE_ID),
        ]
    );
    assert_eq!(SHOW_HOME_COMMAND_ID, "app.show_home");
    assert_eq!(SHOW_TEMPLATES_COMMAND_ID, "app.show_templates");
    assert_ne!(SHOW_HOME_COMMAND_ID, SHOW_TEMPLATES_COMMAND_ID);
    assert_eq!(
        registry
            .commands()
            .iter()
            .map(|command| command.id)
            .collect::<Vec<_>>(),
        vec![SHOW_HOME_COMMAND_ID, SHOW_TEMPLATES_COMMAND_ID]
    );

    let routes = RouteRegistry::bootstrap();
    assert_eq!(
        registry
            .resolve_route(&routes, SHOW_HOME_COMMAND_ID)
            .map(|route| route.id),
        Ok(HOME_ROUTE_ID)
    );
    assert_eq!(
        registry
            .resolve_route(&routes, SHOW_TEMPLATES_COMMAND_ID)
            .map(|route| route.id),
        Ok(TEMPLATES_ROUTE_ID)
    );
    assert_eq!(
        registry.resolve_route(&routes, "app.show_unknown"),
        Err(DispatchError::Command(CommandError::UnknownCommand(
            "app.show_unknown".to_owned()
        )))
    );

    let mut missing_target = CommandRegistry::new();
    assert_eq!(
        missing_target.register(CommandSpec::new("app.show_missing", "app.page.missing")),
        Ok(())
    );
    assert_eq!(
        missing_target.resolve_route(&routes, "app.show_missing"),
        Err(DispatchError::Route(RouteError::UnknownRoute(
            "app.page.missing".to_owned()
        )))
    );
}

#[test]
fn command_registry_rejects_duplicate_id() {
    let mut duplicate = CommandRegistry::bootstrap();
    assert_eq!(
        duplicate.register(CommandSpec::new(SHOW_HOME_COMMAND_ID, HOME_ROUTE_ID)),
        Err(CommandError::DuplicateCommand(
            SHOW_HOME_COMMAND_ID.to_owned()
        ))
    );
    assert_eq!(duplicate.commands().len(), 2);
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

#[test]
fn headless_bootstrap_window_shows_placeholder_and_navigates_between_routes() -> Result<(), String>
{
    const HOME_BODY: &str =
        "NKO-100 bootstrap placeholder for Home — the NKO-101 Home shell is not wired yet.";
    const TEMPLATES_BODY: &str = "NKO-100 bootstrap placeholder for Templates — the NKO-101 Templates shell is not wired yet.";
    let mut app = start_headless()?;
    assert_eq!(app.window_ids()?, vec!["main".to_owned()]);
    let state = app.window_state("main")?.expect("main window state");
    assert!(state.visible);

    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:page-title"), "Home");
    assert_eq!(view_text(&app, "id:page-body"), HOME_BODY);
    assert_eq!(
        view_text(&app, "id:bootstrap-notice"),
        "NKO-100 bootstrap placeholder — the NKO-101 shell is not wired yet."
    );
    assert!(!app.screen().matches("id:page-templates")?);

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert_eq!(view_text(&app, "id:page-title"), "Templates");
    assert_eq!(view_text(&app, "id:page-body"), TEMPLATES_BODY);
    assert!(!app.screen().matches("id:page-home")?);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:page-title"), "Home");
    assert_eq!(view_text(&app, "id:page-body"), HOME_BODY);
    assert!(!app.screen().matches("id:page-templates")?);
    assert_eq!(app.window_ids()?, vec!["main".to_owned()]);
    Ok(())
}
