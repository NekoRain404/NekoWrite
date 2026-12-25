use std::sync::Arc;

use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError};

use super::*;
use crate::route::{HOME_ROUTE_ID, RouteRegistry};
use crate::startup_migration::page_panel;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[derive(Debug)]
struct MatchProbe;

impl RootProbe for MatchProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

#[derive(Debug)]
struct OtherProbe;

impl RootProbe for OtherProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

#[test]
fn props_compare_probe_by_pointer_and_other_fields_by_value() {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(MatchProbe);
    let other: Arc<dyn RootProbe + Send + Sync> = Arc::new(OtherProbe);
    let first = AppProps::new(StartupPlan::empty(), Arc::clone(&probe));
    let same = AppProps::new(StartupPlan::empty(), Arc::clone(&probe));
    let other_probe = AppProps::new(StartupPlan::empty(), other);
    let other_generation = AppProps::with_initial_generation(StartupPlan::empty(), probe, 1);
    assert!(first == same);
    assert!(first != other_probe);
    assert!(first != other_generation);
}

#[test]
fn verified_root_port_injection_compares_by_pointer() {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(MatchProbe);
    let port: Arc<dyn nekooffice_platform::VerifiedRootPort> =
        Arc::new(nekooffice_platform::LinuxVerifiedRootPort::new());
    let injected = AppProps::new(StartupPlan::empty(), Arc::clone(&probe))
        .with_verified_root_port(Arc::clone(&port));
    let same = AppProps::new(StartupPlan::empty(), probe).with_verified_root_port(port);
    assert!(injected == same);
}

#[test]
fn existing_file_replace_port_injection_compares_by_pointer() {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(MatchProbe);
    let port: Arc<dyn nekooffice_platform::existing_file_replace::ExistingFileReplacePort> =
        Arc::new(nekooffice_platform::LinuxExistingFileReplacePort::new());
    let injected = AppProps::new(StartupPlan::empty(), Arc::clone(&probe))
        .with_existing_file_replace_port(Arc::clone(&port));
    let same = AppProps::new(StartupPlan::empty(), probe).with_existing_file_replace_port(port);
    assert!(injected == same);
}

#[test]
fn error_page_has_full_identity_and_readable_message() {
    let page = resolved_page(&RouteRegistry::bootstrap(), "app.page.missing");
    assert_eq!(page.key, "error:app.page.missing");
    assert_eq!(page.test_id, "page-error");
    assert_eq!(
        page.error.as_deref(),
        Some("Unknown route: app.page.missing")
    );
}

#[component]
fn ErrorPageFixture() -> impl IntoElement {
    let page = signal(resolved_page(
        &RouteRegistry::bootstrap(),
        "app.page.missing",
    ));
    nsh_core::element::desktop::window()
        .id("error-fixture")
        .title("Error page fixture")
        .content(move || page_panel(page.read_only()))
}

#[test]
fn error_page_outer_and_message_selectors_are_unique() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(nsh_core::element::Root::of::<ErrorPageFixture>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:page-error")?;
    app.wait_for("id:page-error-message")?;
    assert_eq!(app.screen().count("id:page-error")?, 1);
    assert_eq!(app.screen().count("id:page-error-message")?, 1);
    let outer = app
        .screen()
        .accessibility(Some("id:page-error"))?
        .expect("unique outer error page");
    assert!(outer.name.contains("Route error"), "{}", outer.name);
    let message = app
        .screen()
        .accessibility(Some("id:page-error-message"))?
        .expect("unique error message");
    assert!(
        message.name.contains("Unknown route: app.page.missing"),
        "{}",
        message.name
    );
    Ok(())
}

#[test]
fn known_pages_keep_route_identity_and_placeholder_content() {
    let registry = RouteRegistry::bootstrap();
    let home = resolved_page(&registry, HOME_ROUTE_ID);
    assert_eq!(home.key, "route:app.page.home");
    assert_eq!(home.title, "Home");
    assert_eq!(
        home.body,
        "NKO-100 bootstrap placeholder for Home — the NKO-101 Home shell is not wired yet."
    );
    assert_eq!(home.test_id, "page-home");
    let templates = resolved_page(&registry, "app.page.templates");
    assert_eq!(templates.key, "route:app.page.templates");
    assert_eq!(templates.test_id, "page-templates");
}
