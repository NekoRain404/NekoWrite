use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_appearance::{Observed, SystemColor, SystemMotion};
use nekooffice_platform::LinuxSystemAppearancePort;
use nekooffice_platform::system_appearance::{
    AppearanceCancel, AppearanceReadRequest, SystemAppearancePort, SystemAppearancePortError,
    SystemAppearanceRead, UnavailableSystemAppearancePort,
};

#[test]
fn unavailable_port_reports_unknown_and_refuses_watch() {
    let port = UnavailableSystemAppearancePort;
    let result = Rc::new(RefCell::new(None));
    let captured = Rc::clone(&result);
    let request = AppearanceReadRequest::new(7);
    port.read(
        request,
        AppearanceCancel::new(),
        Rc::new(move |read| *captured.borrow_mut() = Some(read)),
    );
    assert_eq!(
        *result.borrow(),
        Some(SystemAppearanceRead::unknown(request))
    );
    assert!(matches!(
        port.watch(Rc::new(|| {})),
        Err(SystemAppearancePortError::Unavailable)
    ));
}

#[test]
fn cancel_token_is_idempotent_and_runs_registered_callbacks_once() {
    let cancel = AppearanceCancel::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let captured = Arc::clone(&calls);
    cancel.on_cancel(move || {
        captured.fetch_add(1, Ordering::SeqCst);
    });
    assert!(!cancel.is_cancelled());
    cancel.cancel();
    cancel.cancel();
    assert!(cancel.is_cancelled());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // Registering after cancellation invokes immediately without reviving.
    let captured = Arc::clone(&calls);
    cancel.on_cancel(move || {
        captured.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn linux_port_is_send_sync_and_pre_cancelled_read_suppresses_portal_access() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LinuxSystemAppearancePort>();

    let port = LinuxSystemAppearancePort::new();
    let cancel = AppearanceCancel::new();
    cancel.cancel();
    let result = Rc::new(RefCell::new(None));
    let captured = Rc::clone(&result);
    let request = AppearanceReadRequest::new(9);
    port.read(
        request,
        cancel,
        Rc::new(move |read| *captured.borrow_mut() = Some(read)),
    );
    // A pre-cancelled request completes as unknown without starting a portal
    // round trip or waiting for the three-second timeout.
    let read = result.borrow().expect("pre-cancelled completion");
    assert_eq!(read.request, request);
    assert_eq!(read.color, Observed::Unknown);
    assert_eq!(read.motion, Observed::<SystemMotion>::Unknown);
    assert_ne!(read.color, Observed::Known(SystemColor::Dark));
}

mod private_portal {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use nekooffice_appearance::{Observed, SystemColor, SystemMotion};
    use nekooffice_platform::LinuxSystemAppearancePort;
    use nekooffice_platform::system_appearance::{
        AppearanceCancel, AppearanceReadRequest, SubscriptionStatus, SystemAppearancePort,
        SystemAppearanceRead,
    };
    use nsh_platform_linux::gtk4::gio;
    use nsh_platform_linux::gtk4::glib::{self, variant::ToVariant};

    const BUS: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SETTINGS: &str = "org.freedesktop.portal.Settings";
    const XML: &str = r#"
      <node>
        <interface name="org.freedesktop.portal.Settings">
          <method name="ReadOne">
            <arg type="s" direction="in"/>
            <arg type="s" direction="in"/>
            <arg type="v" direction="out"/>
          </method>
          <signal name="SettingChanged">
            <arg type="s"/><arg type="s"/><arg type="v"/>
          </signal>
        </interface>
      </node>"#;

    struct Bus(Child);

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn start_bus() -> (String, Bus) {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start private dbus-daemon");
        let stdout = child.stdout.take().expect("dbus-daemon stdout");
        let mut reader = BufReader::new(stdout);
        let mut address = String::new();
        reader.read_line(&mut address).expect("read bus address");
        assert!(
            address.starts_with("unix:"),
            "unexpected address {address:?}"
        );
        (address.trim().to_owned(), Bus(child))
    }

    fn service_connection(address: &str) -> gio::DBusConnection {
        let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let connection = gio::DBusConnection::for_address_sync(
            address,
            flags,
            None::<&gio::DBusAuthObserver>,
            None::<&gio::Cancellable>,
        )
        .expect("connect private bus");
        let reply = connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(BUS, 0u32).to_variant()),
                Some(glib::VariantTy::new("(u)").expect("signature")),
                gio::DBusCallFlags::NONE,
                -1,
                None::<&gio::Cancellable>,
            )
            .expect("request portal name");
        let (result,) = reply.get::<(u32,)>().expect("RequestName reply");
        assert_eq!(result, 1, "primary owner");
        connection
    }

    fn register_portal(
        connection: &gio::DBusConnection,
        reply: Arc<AtomicU32>,
        pending: Rc<RefCell<Vec<gio::DBusMethodInvocation>>>,
    ) {
        let node = gio::DBusNodeInfo::for_xml(XML).expect("portal XML");
        let interface = node
            .lookup_interface(SETTINGS)
            .expect("portal Settings interface");
        connection
            .register_object(PATH, &interface)
            .method_call(
                move |_connection, _sender, _path, _iface, method, _params, invocation| {
                    if method != "ReadOne" {
                        invocation
                            .return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method);
                        return;
                    }
                    let value = match reply.load(Ordering::SeqCst) {
                        0xffff => None,
                        value => Some(value),
                    };
                    match value {
                        Some(value) => {
                            invocation.return_value(Some(&(value.to_variant(),).to_variant()))
                        }
                        None => pending.borrow_mut().push(invocation),
                    }
                },
            )
            .build()
            .expect("register portal object");
    }

    fn pump_until(
        context: &glib::MainContext,
        timeout: Duration,
        mut condition: impl FnMut() -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            while context.pending() {
                let _ = context.iteration(false);
            }
            if condition() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn pump(context: &glib::MainContext, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            while context.pending() {
                let _ = context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn fake_portal_read_signal_timeout_and_recovery_on_private_bus() {
        let (address, _bus) = start_bus();
        let service = service_connection(&address);
        let reply = Arc::new(AtomicU32::new(1));
        let pending = Rc::new(RefCell::new(Vec::new()));
        register_portal(&service, Arc::clone(&reply), Rc::clone(&pending));
        let port = LinuxSystemAppearancePort::with_session_address(address.as_str());

        let context = glib::MainContext::default();
        let _guard = context.acquire().expect("acquire main context");
        assert!(
            !nsh_platform_linux::gtk4::is_initialized(),
            "this test asserts the GTK-uninitialized path"
        );

        // Dead bus with no GTK source: watch still returns Ok, then reports
        // asynchronous Unavailable so the app can show SubscriptionUnavailable.
        let dead = LinuxSystemAppearancePort::with_session_address(
            "unix:path=/definitely/missing/nko-appearance-bus",
        );
        let dead_statuses = Rc::new(RefCell::new(Vec::new()));
        let dead_seen = Rc::clone(&dead_statuses);
        let dead_watch = dead
            .watch(Rc::new(|| {}))
            .expect("explicit dead address keeps watch asynchronous");
        dead_watch.set_status_listener(Rc::new(move |status| {
            dead_seen.borrow_mut().push(status);
        }));
        assert!(pump_until(&context, Duration::from_secs(2), || {
            !dead_statuses.borrow().is_empty()
        }));
        assert_eq!(dead_statuses.borrow()[0], SubscriptionStatus::Unavailable);
        dead_watch.close();

        let read_color = |port: &LinuxSystemAppearancePort, value: u64| {
            let slot = Rc::new(RefCell::new(None));
            let captured = Rc::clone(&slot);
            let request = AppearanceReadRequest::new(value);
            port.read(
                request,
                AppearanceCancel::new(),
                Rc::new(move |result| *captured.borrow_mut() = Some(result)),
            );
            (slot, request)
        };

        // Successful asynchronous ReadOne with the frozen portal mapping.
        let (slot, request) = read_color(&port, 1);
        assert!(pump_until(&context, Duration::from_secs(2), || {
            slot.borrow().is_some()
        }));
        let result: SystemAppearanceRead = slot.borrow().expect("first result");
        assert_eq!(result.request, request);
        assert_eq!(result.color, Observed::Known(SystemColor::Dark));
        assert_eq!(result.motion, Observed::<SystemMotion>::Unknown);

        // SettingChanged wakes the watcher.
        let changes = Rc::new(RefCell::new(0usize));
        let changed_counts = Rc::clone(&changes);
        let watch = port
            .watch(Rc::new(move || *changed_counts.borrow_mut() += 1))
            .expect("watch");
        let statuses = Rc::new(RefCell::new(Vec::new()));
        let status_counts = Rc::clone(&statuses);
        watch.set_status_listener(Rc::new(move |status| {
            status_counts.borrow_mut().push(status);
        }));
        assert!(pump_until(&context, Duration::from_secs(2), || {
            !statuses.borrow().is_empty()
        }));
        assert_eq!(
            statuses.borrow()[0],
            SubscriptionStatus::Partial,
            "private bus portal subscription is active while GTK source is uninitialized"
        );
        let mut emitted = false;
        for _ in 0..20 {
            service
                .emit_signal(
                    None,
                    PATH,
                    SETTINGS,
                    "SettingChanged",
                    Some(
                        &(
                            "org.freedesktop.appearance",
                            "color-scheme",
                            2u32.to_variant(),
                        )
                            .to_variant(),
                    ),
                )
                .expect("emit SettingChanged");
            if pump_until(&context, Duration::from_millis(50), || {
                *changes.borrow() > 0
            }) {
                emitted = true;
                break;
            }
        }
        assert!(emitted, "portal signal reaches the watcher");

        // Losing and regaining the portal name wakes the watcher and a fresh
        // read reaches the replacement service.
        let before_restart = *changes.borrow();
        service
            .close_sync(None::<&gio::Cancellable>)
            .expect("close portal service");
        assert!(pump_until(&context, Duration::from_secs(2), || {
            *changes.borrow() > before_restart
        }));
        let service = service_connection(&address);
        register_portal(&service, Arc::clone(&reply), Rc::clone(&pending));
        reply.store(2, Ordering::SeqCst);
        let (slot, request) = read_color(&port, 9);
        assert!(pump_until(&context, Duration::from_secs(2), || {
            slot.borrow().is_some()
        }));
        let result = slot.borrow().expect("restarted portal result");
        assert_eq!(result.request, request);
        assert_eq!(result.color, Observed::Known(SystemColor::Light));

        // No reply: frozen three-second timeout returns Unknown for color, and
        // a later foreground/retry read on the same port recovers.
        reply.store(0xffff, Ordering::SeqCst);
        let started = Instant::now();
        let (slot, request) = read_color(&port, 2);
        assert!(pump_until(&context, Duration::from_secs(5), || {
            slot.borrow().is_some()
        }));
        let result = slot.borrow().expect("timeout result");
        assert!(
            started.elapsed() >= Duration::from_secs(2),
            "timeout honored"
        );
        assert_eq!(result.request, request);
        assert_eq!(result.color, Observed::Unknown);
        reply.store(2, Ordering::SeqCst);
        let (slot, request) = read_color(&port, 3);
        assert!(pump_until(&context, Duration::from_secs(2), || {
            slot.borrow().is_some()
        }));
        let result = slot.borrow().expect("recovered result");
        assert_eq!(result.request, request);
        assert_eq!(result.color, Observed::Known(SystemColor::Light));

        // Cancellation after issue completes immediately as Unknown.
        reply.store(0xffff, Ordering::SeqCst);
        let slot = Rc::new(RefCell::new(None));
        let captured = Rc::clone(&slot);
        let cancel = AppearanceCancel::new();
        port.read(
            AppearanceReadRequest::new(4),
            cancel.clone(),
            Rc::new(move |result| *captured.borrow_mut() = Some(result)),
        );
        cancel.cancel();
        assert!(pump_until(&context, Duration::from_millis(200), || {
            slot.borrow().is_some()
        }));
        assert_eq!(slot.borrow().expect("cancelled").color, Observed::Unknown);
        let changes_before_close = *changes.borrow();
        watch.close();
        service
            .emit_signal(
                None,
                PATH,
                SETTINGS,
                "SettingChanged",
                Some(
                    &(
                        "org.freedesktop.appearance",
                        "color-scheme",
                        2u32.to_variant(),
                    )
                        .to_variant(),
                ),
            )
            .expect("emit after close");
        pump(&context, Duration::from_millis(80));
        assert_eq!(
            *changes.borrow(),
            changes_before_close,
            "closed watch unsubscribes"
        );
        drop(pending);
    }

    #[test]
    #[ignore = "requires a GTK display; run under xvfb-run"]
    fn set_color_scheme_gtk_side_effect_does_not_change_portal_color_or_motion_source() {
        nsh_platform_linux::gtk4::init().expect("GTK display");
        let settings = nsh_platform_linux::gtk4::Settings::default().expect("GTK settings");
        settings.set_gtk_enable_animations(false);
        settings.set_gtk_application_prefer_dark_theme(true);

        let port = LinuxSystemAppearancePort::with_session_address(
            "unix:path=/definitely/missing/nko-appearance-bus",
        );
        let context = glib::MainContext::default();
        let _guard = context.acquire().expect("acquire main context");
        let read = |request: u64| {
            let slot = Rc::new(RefCell::new(None));
            let captured = Rc::clone(&slot);
            port.read(
                AppearanceReadRequest::new(request),
                AppearanceCancel::new(),
                Rc::new(move |result| *captured.borrow_mut() = Some(result)),
            );
            assert!(pump_until(&context, Duration::from_secs(2), || {
                slot.borrow().is_some()
            }));
            slot.borrow().expect("read result")
        };

        let first = read(1);
        assert_eq!(
            first.color,
            Observed::Unknown,
            "GTK color must not feed the portal color source"
        );
        assert_eq!(first.motion, Observed::Known(SystemMotion::Reduce));
        // NSH set_color_scheme changes these GTK appearance properties; the
        // read-only adapter must neither read them as system color nor write
        // the motion property it observed.
        assert!(settings.is_gtk_application_prefer_dark_theme());
        assert!(!settings.is_gtk_enable_animations());

        settings.set_gtk_application_prefer_dark_theme(false);
        let second = read(2);
        assert_eq!(second.color, Observed::Unknown);
        assert_eq!(second.motion, Observed::Known(SystemMotion::Reduce));
    }
}
