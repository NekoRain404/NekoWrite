//! NKO-112 app slice: appearance snapshot publication, OS read/cancel/stale
//! ordering and the frozen read-only settings panel contract.

#![cfg(target_os = "linux")]

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_appearance::{Observed, SystemColor, SystemMotion};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::system_appearance::{
    AppearanceCancel, AppearanceReadRequest, SubscriptionStatus, SystemAppearancePort,
    SystemAppearancePortError, SystemAppearanceRead, SystemAppearanceWatch,
};
use nsh_core::element::set_interval;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use fake::ReadStep;

#[path = "settings_appearance/failures.rs"]
mod failures;
#[allow(dead_code)]
#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "settings_appearance/flow.rs"]
mod flow;
#[allow(dead_code)]
#[path = "settings_persist/support.rs"]
mod support;
#[path = "settings_appearance/view.rs"]
mod view;

struct CompleteCommand {
    request: u64,
    color: Observed<SystemColor>,
    motion: Observed<SystemMotion>,
}

#[derive(Default)]
struct Shared {
    pending_reads: Vec<u64>,
    read_requests: Vec<u64>,
    commands: VecDeque<CompleteCommand>,
    cancelled: Vec<(u64, bool)>,
    watch_fail: bool,
    watch_calls: usize,
    watch_emitted: u64,
    watch_closed: bool,
    status_events: VecDeque<SubscriptionStatus>,
    current_status: Option<SubscriptionStatus>,
}

#[derive(Clone)]
pub(crate) struct FakePort {
    shared: Arc<Mutex<Shared>>,
}

impl SystemAppearancePort for FakePort {
    fn read(
        &self,
        request: AppearanceReadRequest,
        cancel: AppearanceCancel,
        done: Rc<dyn Fn(SystemAppearanceRead)>,
    ) {
        let id = request.get();
        {
            let mut shared = self.shared.lock().expect("fake appearance state");
            shared.read_requests.push(id);
            shared.pending_reads.push(id);
        }
        let shared = Arc::clone(&self.shared);
        let consumed = std::cell::Cell::new(false);
        set_interval(Duration::from_millis(5), move || {
            if consumed.get() {
                return;
            }
            let (command, cancelled) = {
                let mut state = shared.lock().expect("fake appearance state");
                state.cancelled.retain(|(item, _)| *item != id);
                state.cancelled.push((id, cancel.is_cancelled()));
                let position = state
                    .commands
                    .iter()
                    .position(|command| command.request == id);
                let command = position.and_then(|index| state.commands.remove(index));
                (command, cancel.is_cancelled())
            };
            let Some(command) = command else {
                let _ = cancelled;
                return;
            };
            consumed.set(true);
            done(SystemAppearanceRead {
                request,
                color: command.color,
                motion: command.motion,
            });
        });
    }

    fn watch(
        &self,
        changed: Rc<dyn Fn()>,
    ) -> Result<Box<dyn SystemAppearanceWatch>, SystemAppearancePortError> {
        let fail = {
            let mut shared = self.shared.lock().expect("fake appearance state");
            shared.watch_calls += 1;
            shared.watch_fail
        };
        if fail {
            return Err(SystemAppearancePortError::Unavailable);
        }
        let shared = Arc::clone(&self.shared);
        let closed = Rc::new(std::cell::Cell::new(false));
        let closed_interval = Rc::clone(&closed);
        let seen =
            std::cell::Cell::new(shared.lock().expect("fake appearance state").watch_emitted);
        set_interval(Duration::from_millis(5), move || {
            if closed_interval.get() {
                return;
            }
            let current = shared.lock().expect("fake appearance state").watch_emitted;
            if current > seen.get() {
                seen.set(current);
                changed();
            }
        });
        Ok(Box::new(FakeWatch {
            shared: Arc::clone(&self.shared),
            closed,
        }))
    }
}

struct FakeWatch {
    shared: Arc<Mutex<Shared>>,
    closed: Rc<std::cell::Cell<bool>>,
}

impl SystemAppearanceWatch for FakeWatch {
    fn close(&self) {
        self.closed.set(true);
        self.shared
            .lock()
            .expect("fake appearance state")
            .watch_closed = true;
    }

    fn set_status_listener(&self, listener: Rc<dyn Fn(SubscriptionStatus)>) {
        let current = self
            .shared
            .lock()
            .expect("fake appearance state")
            .current_status;
        if let Some(status) = current {
            listener(status);
        }
        let shared = Arc::clone(&self.shared);
        let closed = Rc::clone(&self.closed);
        set_interval(Duration::from_millis(5), move || {
            if closed.get() {
                return;
            }
            let status = shared
                .lock()
                .expect("fake appearance state")
                .status_events
                .pop_front();
            if let Some(status) = status {
                listener(status);
            }
        });
    }
}

pub(crate) struct FakeHandle {
    shared: Arc<Mutex<Shared>>,
}

impl FakeHandle {
    pub(crate) fn complete_next(
        &self,
        color: Observed<SystemColor>,
        motion: Observed<SystemMotion>,
    ) -> bool {
        let mut shared = self.shared.lock().expect("fake appearance state");
        if shared.pending_reads.is_empty() {
            return false;
        }
        let request = shared.pending_reads.remove(0);
        shared.commands.push_back(CompleteCommand {
            request,
            color,
            motion,
        });
        true
    }

    pub(crate) fn read_request_count(&self) -> usize {
        self.shared
            .lock()
            .expect("fake appearance state")
            .read_requests
            .len()
    }

    pub(crate) fn pending_requests(&self) -> Vec<u64> {
        self.shared
            .lock()
            .expect("fake appearance state")
            .pending_reads
            .clone()
    }

    pub(crate) fn push_subscription_status(&self, status: SubscriptionStatus) {
        let mut shared = self.shared.lock().expect("fake appearance state");
        shared.current_status = Some(status);
        shared.status_events.push_back(status);
    }

    pub(crate) fn prepare_subscription_status(&self, status: SubscriptionStatus) {
        self.shared
            .lock()
            .expect("fake appearance state")
            .current_status = Some(status);
    }

    pub(crate) fn emit_change(&self) -> bool {
        let mut shared = self.shared.lock().expect("fake appearance state");
        if shared.watch_fail {
            return false;
        }
        shared.watch_emitted = shared.watch_emitted.wrapping_add(1);
        true
    }

    pub(crate) fn cancellation_seen(&self, request: u64) -> Option<bool> {
        self.shared
            .lock()
            .expect("fake appearance state")
            .cancelled
            .iter()
            .rev()
            .find_map(|(id, cancelled)| (*id == request).then_some(*cancelled))
    }
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

pub(crate) fn start_without_root(watch_fail: bool) -> Result<(Headless, FakeHandle), String> {
    let shared = Arc::new(Mutex::new(Shared {
        watch_fail,
        ..Shared::default()
    }));
    let port = FakePort {
        shared: Arc::clone(&shared),
    };
    let props = AppProps::new(
        StartupPlan::empty(),
        Arc::new(AbsentProbe) as Arc<dyn RootProbe + Send + Sync>,
    )
    .with_system_appearance_port(Arc::new(port));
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
    Ok((app, FakeHandle { shared }))
}

#[derive(Default)]
struct ImmediateShared {
    outcomes: VecDeque<(Observed<SystemColor>, Observed<SystemMotion>)>,
    reads: usize,
    watch_fail: bool,
    watches: usize,
}

#[derive(Clone)]
pub(crate) struct ImmediatePort {
    shared: Arc<Mutex<ImmediateShared>>,
}

impl SystemAppearancePort for ImmediatePort {
    fn read(
        &self,
        request: AppearanceReadRequest,
        _cancel: AppearanceCancel,
        done: Rc<dyn Fn(SystemAppearanceRead)>,
    ) {
        let outcome = {
            let mut shared = self.shared.lock().expect("immediate appearance");
            shared.reads += 1;
            shared.outcomes.pop_front()
        };
        let (color, motion) = outcome.unwrap_or((Observed::Unknown, Observed::Unknown));
        done(SystemAppearanceRead {
            request,
            color,
            motion,
        });
    }

    fn watch(
        &self,
        _changed: Rc<dyn Fn()>,
    ) -> Result<Box<dyn SystemAppearanceWatch>, SystemAppearancePortError> {
        let mut shared = self.shared.lock().expect("immediate appearance");
        shared.watches += 1;
        if shared.watch_fail {
            Err(SystemAppearancePortError::Unavailable)
        } else {
            Ok(Box::new(ImmediateWatch))
        }
    }
}

struct ImmediateWatch;

impl SystemAppearanceWatch for ImmediateWatch {
    fn close(&self) {}
}

pub(crate) struct ImmediateHandle {
    shared: Arc<Mutex<ImmediateShared>>,
}

impl ImmediateHandle {
    pub(crate) fn new(
        watch_fail: bool,
        color: Observed<SystemColor>,
        motion: Observed<SystemMotion>,
    ) -> Self {
        let shared = Arc::new(Mutex::new(ImmediateShared {
            outcomes: VecDeque::from([(color, motion)]),
            watch_fail,
            ..ImmediateShared::default()
        }));
        Self { shared }
    }

    pub(crate) fn port(&self) -> ImmediatePort {
        ImmediatePort {
            shared: Arc::clone(&self.shared),
        }
    }

    pub(crate) fn push(&self, color: Observed<SystemColor>, motion: Observed<SystemMotion>) {
        self.shared
            .lock()
            .expect("immediate appearance")
            .outcomes
            .push_back((color, motion));
    }

    pub(crate) fn set_watch_fail(&self, fail: bool) {
        self.shared.lock().expect("immediate appearance").watch_fail = fail;
    }

    pub(crate) fn watch_calls(&self) -> usize {
        self.shared.lock().expect("immediate appearance").watches
    }

    pub(crate) fn read_request_count(&self) -> usize {
        self.shared.lock().expect("immediate appearance").reads
    }
}

pub(crate) fn start_with_immediate(
    watch_fail: bool,
    color: Observed<SystemColor>,
    motion: Observed<SystemMotion>,
) -> Result<(Headless, ImmediateHandle), String> {
    let shared = Arc::new(Mutex::new(ImmediateShared {
        watch_fail,
        ..ImmediateShared::default()
    }));
    shared
        .lock()
        .expect("immediate appearance")
        .outcomes
        .push_back((color, motion));
    let port = ImmediatePort {
        shared: Arc::clone(&shared),
    };
    let props = AppProps::new(
        StartupPlan::empty(),
        Arc::new(AbsentProbe) as Arc<dyn RootProbe + Send + Sync>,
    )
    .with_system_appearance_port(Arc::new(port));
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
    Ok((app, ImmediateHandle { shared }))
}

#[allow(dead_code)]
fn start_headless(props: AppProps) -> Result<Headless, String> {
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

pub(crate) fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

pub(crate) fn wait_for_text(
    app: &mut Headless,
    selector: &str,
    expected: &str,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}, got {:?}; texts {:?}",
                view_text(app, selector),
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(crate) fn pump(app: &mut Headless, duration: Duration) -> Result<(), String> {
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        app.next_change(Duration::from_millis(10))?;
    }
    Ok(())
}

pub(crate) fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}
