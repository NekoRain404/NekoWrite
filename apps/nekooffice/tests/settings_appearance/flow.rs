use super::support::*;
use super::*;
use nekooffice_platform::settings::{ColorSchemeChoice, SettingsDocument, ThemeId};
use nekooffice_platform::{LinuxVerifiedRootPort, VerifiedRootPort};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};

fn start_authorized(
    tag: &str,
    reads: Vec<super::fake::ReadStep>,
    writes: Vec<super::fake::WriteStep>,
    appearance: &ImmediateHandle,
) -> Result<(Headless, FakeSettingsLease, super::fake::FakeSettingsPort), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = super::fake::FakeSettingsPort::new(reads, writes);
    let lease = fake.install(seed + 1);
    let port: Arc<dyn VerifiedRootPort> = Arc::new(LinuxVerifiedRootPort::new());
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(port)
        .with_verified_root_seeds(0, seed)
        .with_system_appearance_port(Arc::new(appearance.port()));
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
    authorize_existing_root(&mut app)?;
    let lease = FakeSettingsLease {
        _inner: lease,
        _base: base,
    };
    Ok((app, lease, fake))
}

struct FakeSettingsLease {
    _inner: super::fake::FakeLease,
    _base: std::path::PathBuf,
}

fn persisted_theme_light_settings() -> Vec<u8> {
    let future = ThemeId::parse("future-pack").expect("id");
    SettingsDocument::default()
        .with_theme_id(&future)
        .with_color_scheme(ColorSchemeChoice::Dark)
        .encode()
        .expect("encode")
        .into_bytes()
}

#[test]
fn manual_light_is_not_overwritten_by_os_reads_but_motion_follows() -> Result<(), String> {
    let appearance = ImmediateHandle::new(
        false,
        Observed::Known(SystemColor::Light),
        Observed::Known(SystemMotion::Reduce),
    );
    let reads = vec![initial_system()];
    let writes = vec![
        super::fake::WriteStep::immediate(super::fake::WriteReply::Replaced(
            super::fake::baseline(2),
        )),
        super::fake::WriteStep::immediate(super::fake::WriteReply::Replaced(
            super::fake::baseline(3),
        )),
    ];
    let (mut app, _lease, _fake) =
        start_authorized("appearance-manual", reads, writes, &appearance)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert_eq!(appearance.read_request_count(), 1);

    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    // Applying NSH appearance must not feed back into the system port as a read.
    assert_eq!(appearance.read_request_count(), 1);
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0xfbfaf6ff)
    );

    appearance.push(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::NoPreference),
    );
    app.set_environment("appearance.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("appearance.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_for_text(&mut app, "id:settings-reduced-motion-value", "Off (system)")?;
    // Manual Light survives the OS Dark reply, while motion follows the OS.
    assert_eq!(view_text(&app, "id:settings-color-light"), "Light");
    let light = app
        .screen()
        .accessibility(Some("id:settings-color-light"))?
        .expect("light radio");
    assert_eq!(light.checked, Some(nsh_core::Checked::True));
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0xfbfaf6ff)
    );
    assert_eq!(appearance.read_request_count(), 2);
    Ok(())
}

#[test]
fn unknown_saved_theme_shows_no_selected_radio_and_builtin_recovers_without_rewriting_on_color()
-> Result<(), String> {
    let appearance = ImmediateHandle::new(
        false,
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::Reduce),
    );
    let bytes = persisted_theme_light_settings();
    let reads = vec![super::fake::ReadStep::immediate(
        super::fake::ReadReply::Present {
            bytes,
            baseline: super::fake::baseline(1),
        },
    )];
    let writes = vec![
        super::fake::WriteStep::immediate(super::fake::WriteReply::Replaced(
            super::fake::baseline(2),
        )),
        super::fake::WriteStep::immediate(super::fake::WriteReply::Replaced(
            super::fake::baseline(3),
        )),
    ];
    let (mut app, _lease, fake) =
        start_authorized("appearance-unknown-theme", reads, writes, &appearance)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    let builtin = app
        .screen()
        .accessibility(Some("id:settings-theme-builtin"))?
        .expect("builtin radio");
    assert_ne!(builtin.checked, Some(nsh_core::Checked::True));
    assert!(!builtin.disabled, "builtin remains reachable for recovery");
    assert_eq!(
        view_text(&app, "id:settings-theme-warning"),
        "Saved theme \"future-pack\" is unavailable. Using Built-in. It will be kept until you choose a theme."
    );
    for selector in [
        "id:settings-theme-group",
        "id:settings-theme-builtin",
        "id:settings-theme-warning",
        "id:settings-reduced-motion-value",
        "id:settings-close",
    ] {
        assert_visible_layout(&app, selector)?;
    }

    // Changing color keeps the unknown requested id rather than rewriting it.
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    let first = fake.writes();
    assert_eq!(first.len(), 1);
    let first_doc = SettingsDocument::decode(first[0].request.bytes.as_bytes()).expect("first");
    assert_eq!(first_doc.theme_id().as_str(), "future-pack");
    assert_eq!(
        first_doc.color_scheme(),
        nekooffice_platform::settings::ColorSchemeChoice::Light
    );

    // Choosing Built-in explicitly is the recovery write.
    app.press("id:settings-theme-builtin")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    let second = fake.writes();
    assert_eq!(second.len(), 2);
    let second_doc = SettingsDocument::decode(second[1].request.bytes.as_bytes()).expect("second");
    assert_eq!(second_doc.theme_id(), ThemeId::builtin());
    assert_eq!(
        second_doc.color_scheme(),
        nekooffice_platform::settings::ColorSchemeChoice::Light
    );
    assert!(!present(&app, "id:settings-theme-warning")?);
    Ok(())
}

#[test]
fn root_failure_resets_preference_but_keeps_system_watch_and_motion_rules() -> Result<(), String> {
    let appearance = ImmediateHandle::new(
        false,
        Observed::Known(SystemColor::Light),
        Observed::Known(SystemMotion::Reduce),
    );
    let reads = vec![initial_system()];
    let writes = vec![super::fake::WriteStep::immediate(
        super::fake::WriteReply::Refused(
            nekooffice_platform::settings::SettingsFileRefusal::UnsafeRoot,
        ),
    )];
    let (mut app, _lease, _fake) =
        start_authorized("appearance-root-failure", reads, writes, &appearance)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "root-unsafe", ROOT_UNSAFE_TEXT)?;
    assert!(!app.screen().enabled("id:settings-color-light")?);
    assert_eq!(appearance.read_request_count(), 1);

    // The root is gone, yet OS color/motion observation continues and the
    // effective appearance still uses system rules for the session.
    appearance.push(
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::NoPreference),
    );
    app.set_environment("appearance.root-failure.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("appearance.root-failure.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_for_text(&mut app, "id:settings-reduced-motion-value", "Off (system)")?;
    assert_eq!(appearance.read_request_count(), 2);
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0x171714ff)
    );
    let system = app
        .screen()
        .accessibility(Some("id:settings-color-system"))?
        .expect("system radio");
    assert_eq!(system.checked, Some(nsh_core::Checked::True));
    assert_eq!(
        view_text(&app, "id:settings-read-only-scope"),
        "Settings are read-only; the built-in appearance with system motion rules is used for this session."
    );
    Ok(())
}

#[test]
fn refused_combined_appearance_does_not_write_half_set_and_new_selection_merges_both()
-> Result<(), String> {
    use super::fake::{Gate, ReleaseOnDrop, WriteReply, WriteStep};

    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let appearance = ImmediateHandle::new(
        false,
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::Reduce),
    );
    let bytes = persisted_theme_light_settings();
    let reads = vec![super::fake::ReadStep::immediate(
        super::fake::ReadReply::Present {
            bytes,
            baseline: super::fake::baseline(1),
        },
    )];
    let writes = vec![
        WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Refused(
                nekooffice_platform::settings::SettingsFileRefusal::Unavailable,
            ),
        },
        WriteStep::immediate(WriteReply::Replaced(super::fake::baseline(3))),
    ];
    let (mut app, _lease, fake) =
        start_authorized("appearance-combined-failure", reads, writes, &appearance)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert!(present(&app, "id:settings-theme-warning")?);

    // First plan carries the theme; color is selected while it is gated.
    app.press("id:settings-theme-builtin")?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    gate.release();
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(
        present(&app, "id:settings-retry")?,
        "group failure stays retryable"
    );
    assert_eq!(fake.writes().len(), 1, "no half-set color-only write");

    // A subsequent manual selection inherits the failed theme and writes both
    // unsaved appearance subfields in one plan.
    app.press("id:settings-color-system")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    let writes = fake.writes();
    assert_eq!(writes.len(), 2);
    let doc = SettingsDocument::decode(writes[1].request.bytes.as_bytes()).expect("write doc");
    assert_eq!(doc.theme_id(), ThemeId::builtin());
    assert_eq!(doc.color_scheme(), ColorSchemeChoice::System);
    assert!(!present(&app, "id:settings-theme-warning")?);
    Ok(())
}

#[test]
fn unknown_theme_warning_rebuilds_id_when_external_refresh_changes_a_to_b() -> Result<(), String> {
    use super::fake::{ReadReply, ReadStep, WriteReply, WriteStep};

    fn unknown_doc(theme: &str, color: ColorSchemeChoice) -> Vec<u8> {
        SettingsDocument::default()
            .with_theme_id(&ThemeId::parse(theme).expect("theme id"))
            .with_color_scheme(color)
            .encode()
            .expect("encode")
            .into_bytes()
    }

    let appearance = ImmediateHandle::new(
        false,
        Observed::Known(SystemColor::Dark),
        Observed::Known(SystemMotion::Reduce),
    );
    let reads = vec![
        ReadStep::immediate(ReadReply::Present {
            bytes: unknown_doc("future-a", ColorSchemeChoice::Dark),
            baseline: super::fake::baseline(1),
        }),
        ReadStep::immediate(ReadReply::Present {
            bytes: unknown_doc("future-b", ColorSchemeChoice::Light),
            baseline: super::fake::baseline(2),
        }),
    ];
    let writes = vec![WriteStep::immediate(WriteReply::Refused(
        nekooffice_platform::settings::SettingsFileRefusal::Changed,
    ))];
    let (mut app, _lease, _fake) = start_authorized(
        "appearance-theme-warning-refresh",
        reads,
        writes,
        &appearance,
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    wait_for_text(
        &mut app,
        "id:settings-theme-warning",
        "Saved theme \"future-a\" is unavailable. Using Built-in. It will be kept until you choose a theme.",
    )?;
    app.press("id:settings-color-light")?;
    wait_for_text(
        &mut app,
        "id:settings-theme-warning",
        "Saved theme \"future-b\" is unavailable. Using Built-in. It will be kept until you choose a theme.",
    )?;
    Ok(())
}

#[test]
fn manual_dark_with_unknown_system_color_does_not_show_light_fallback_warning() -> Result<(), String>
{
    use super::fake::{ReadReply, ReadStep};

    let appearance = ImmediateHandle::new(false, Observed::Unknown, Observed::Unknown);
    let reads = vec![ReadStep::immediate(ReadReply::Present {
        bytes: SettingsDocument::default()
            .with_color_scheme(ColorSchemeChoice::Dark)
            .encode()
            .expect("encode")
            .into_bytes(),
        baseline: super::fake::baseline(1),
    })];
    let (mut app, _lease, _fake) = start_authorized(
        "appearance-manual-unknown-system",
        reads,
        Vec::new(),
        &appearance,
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    let dark = app
        .screen()
        .accessibility(Some("id:settings-color-dark"))?
        .expect("dark radio");
    assert_eq!(dark.checked, Some(nsh_core::Checked::True));
    assert!(!present(&app, "id:settings-system-color-warning")?);
    assert_eq!(
        app.screen()
            .view_style("id:bootstrap-root")?
            .and_then(|style| style.background_color),
        Some(0x171714ff)
    );
    assert_eq!(
        view_text(&app, "id:settings-reduced-motion-value"),
        "On — system setting unavailable"
    );
    Ok(())
}
