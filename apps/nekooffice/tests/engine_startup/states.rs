use super::support::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use nekooffice_app::engine_startup::{
    EngineCheckOutcome, EngineRootFailure, EngineStartupCheckRun, EngineStartupChecker,
    EngineStartupFailure, EngineStartupPlan,
};
use nekooffice_engine_pack::{Incompatibility, ManifestDecodeError, ResourceId, TargetId};

pub struct Gate {
    state: Mutex<GateState>,
    ready: Condvar,
}

struct GateState {
    entered: usize,
    released: bool,
    cancelled: usize,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(GateState {
                entered: 0,
                released: false,
                cancelled: 0,
            }),
            ready: Condvar::new(),
        })
    }

    fn enter(&self) {
        let mut state = self.state.lock().expect("gate");
        state.entered += 1;
        self.ready.notify_all();
    }

    pub fn wait_entered(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate");
        while state.entered < expected {
            let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && state.entered < expected {
                return false;
            }
        }
        true
    }

    pub fn release(&self) {
        let mut state = self.state.lock().expect("gate");
        state.released = true;
        self.ready.notify_all();
    }

    fn observe_cancel(&self) {
        let mut state = self.state.lock().expect("gate");
        state.cancelled += 1;
        self.ready.notify_all();
    }

    pub fn wait_cancelled(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate");
        while state.cancelled < expected {
            let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && state.cancelled < expected {
                return false;
            }
        }
        true
    }
}

#[derive(Clone)]
pub enum Step {
    Immediate(EngineCheckOutcome),
    Blocked {
        gate: Arc<Gate>,
        cancel_aware: bool,
        outcome: EngineCheckOutcome,
    },
}

struct CheckerState {
    scripts: Mutex<VecDeque<Vec<(nekooffice_engine_pack::EngineId, Step)>>>,
    begins: AtomicUsize,
    checks: Mutex<Vec<(usize, nekooffice_engine_pack::EngineId)>>,
    cancels: Mutex<Vec<nekooffice_engine_pack::CancelFlag>>,
    run_arcs: Mutex<Vec<Weak<ScriptedRun>>>,
    runs: Mutex<Vec<Weak<ScriptedRun>>>,
}

#[derive(Clone)]
pub struct ScriptedChecker {
    inner: Arc<CheckerState>,
}

impl ScriptedChecker {
    fn new(scripts: Vec<Vec<(nekooffice_engine_pack::EngineId, Step)>>) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(CheckerState {
                scripts: Mutex::new(scripts.into()),
                begins: AtomicUsize::new(0),
                checks: Mutex::new(Vec::new()),
                cancels: Mutex::new(Vec::new()),
                run_arcs: Mutex::new(Vec::new()),
                runs: Mutex::new(Vec::new()),
            }),
        })
    }

    pub fn begins(&self) -> usize {
        self.inner.begins.load(Ordering::SeqCst)
    }

    pub fn checks(&self) -> Vec<(usize, nekooffice_engine_pack::EngineId)> {
        self.inner.checks.lock().expect("checks").clone()
    }

    pub fn cancels(&self) -> Vec<nekooffice_engine_pack::CancelFlag> {
        self.inner.cancels.lock().expect("cancels").clone()
    }

    pub fn checks_share_run(&self, first: usize) -> bool {
        let arcs = self.inner.run_arcs.lock().expect("run arcs");
        let Some(pair) = arcs.get(first..first + 2) else {
            return false;
        };
        let (Some(a), Some(b)) = (pair[0].upgrade(), pair[1].upgrade()) else {
            return false;
        };
        Arc::ptr_eq(&a, &b)
    }

    pub fn live_runs(&self) -> usize {
        self.inner
            .runs
            .lock()
            .expect("runs")
            .iter()
            .filter(|run| run.upgrade().is_some())
            .count()
    }
}

struct ScriptedRun {
    id: usize,
    steps: Vec<(nekooffice_engine_pack::EngineId, Step)>,
    state: Arc<CheckerState>,
    me: Weak<ScriptedRun>,
}

impl EngineStartupChecker for ScriptedChecker {
    fn begin_run(&self) -> Arc<dyn EngineStartupCheckRun> {
        let id = self.inner.begins.fetch_add(1, Ordering::SeqCst) + 1;
        let steps = self
            .inner
            .scripts
            .lock()
            .expect("scripts")
            .pop_front()
            .unwrap_or_default();
        let run = Arc::new_cyclic(|me| ScriptedRun {
            id,
            steps,
            state: Arc::clone(&self.inner),
            me: me.clone(),
        });
        self.inner
            .runs
            .lock()
            .expect("runs")
            .push(Arc::downgrade(&run));
        run
    }
}

impl EngineStartupCheckRun for ScriptedRun {
    fn check(
        &self,
        target: &nekooffice_app::engine_startup::EngineStartupTarget,
        cancel: &nekooffice_engine_pack::CancelFlag,
    ) -> EngineCheckOutcome {
        self.state
            .checks
            .lock()
            .expect("checks")
            .push((self.id, target.engine().clone()));
        self.state
            .cancels
            .lock()
            .expect("cancels")
            .push(cancel.clone());
        self.state
            .run_arcs
            .lock()
            .expect("run arcs")
            .push(self.me.clone());
        let step = self
            .steps
            .iter()
            .find(|(engine, _)| engine == target.engine())
            .map(|(_, step)| step.clone());
        let Some(step) = step else {
            return EngineCheckOutcome::Failed(EngineStartupFailure::Stopped);
        };
        match step {
            Step::Immediate(outcome) => outcome,
            Step::Blocked {
                gate,
                cancel_aware,
                outcome,
            } => {
                gate.enter();
                if !cancel_aware {
                    let mut state = gate.state.lock().expect("gate");
                    while !state.released {
                        state = gate.ready.wait(state).expect("gate wait");
                    }
                    return outcome;
                }
                loop {
                    {
                        let state = gate.state.lock().expect("gate");
                        if state.released {
                            return outcome;
                        }
                    }
                    if cancel.is_cancelled() {
                        gate.observe_cancel();
                        return EngineCheckOutcome::Cancelled;
                    }
                    let state = gate.state.lock().expect("gate");
                    let (state, _) = gate
                        .ready
                        .wait_timeout(state, Duration::from_millis(10))
                        .expect("gate wait");
                    let released = state.released;
                    drop(state);
                    if released {
                        return outcome;
                    }
                    if cancel.is_cancelled() {
                        gate.observe_cancel();
                        return EngineCheckOutcome::Cancelled;
                    }
                }
            }
        }
    }
}

pub fn script(office: Step, tex: Step) -> Vec<(nekooffice_engine_pack::EngineId, Step)> {
    vec![(office_id(), office), (tex_id(), tex)]
}

pub fn scripted_plan(
    scripts: Vec<Vec<(nekooffice_engine_pack::EngineId, Step)>>,
) -> (Arc<ScriptedChecker>, Arc<EngineStartupPlan>) {
    let checker = ScriptedChecker::new(scripts);
    let plan = Arc::new(
        EngineStartupPlan::with_checker(
            Arc::clone(&checker) as Arc<dyn EngineStartupChecker>,
            targets(),
        )
        .expect("plan"),
    );
    (checker, plan)
}

const PACK_MATCHED: &str = "Engine files match the bundled manifest. Worker startup is not available in this build, so engine features stay disabled.";
const WAITING: &str =
    "Engine check starts after the data folder is ready. Engine features stay disabled for now.";
const MISSING: &str = "Bundled engine files are missing. Reinstall NekoOffice from a complete package; source editing remains available.";
const ROOT_UNSUPPORTED: &str = "This system cannot safely open the bundled engine folder. Check system and filesystem support; no fallback was attempted.";
const UNREADABLE: &str = "Bundled engine files could not be read. Reinstall NekoOffice from a complete package, then retry.";
const CORRUPT: &str =
    "The bundled engine manifest is damaged. Reinstall NekoOffice from a complete package.";
const INCOMPATIBLE: &str = "The bundled engine does not match this app build. Reinstall a complete NekoOffice package; engine features stay disabled.";
const RESOURCE_INVALID: &str = "Bundled engine files failed the integrity check. Reinstall NekoOffice from a complete package; engine features stay disabled.";
const CANCELLED: &str =
    "Engine check was cancelled. Engine features stay disabled; retry the check when ready.";
const STOPPED: &str = "The engine check stopped before it could finish. Engine features stay disabled; retry the check.";
const ZH_WAITING: &str = "数据文件夹就绪后才开始检查引擎。在此之前，引擎功能保持禁用。";
const ZH_MISSING: &str = "随包引擎文件缺失。请重新安装完整的 NekoOffice 包；源码编辑仍然可用。";
const ZH_ROOT_UNSUPPORTED: &str =
    "此系统无法安全打开随包引擎文件夹。请检查系统与文件系统支持；未尝试回退。";
const ZH_UNREADABLE: &str = "无法读取随包引擎文件。请重新安装完整的 NekoOffice 包，然后重试。";
const ZH_CORRUPT: &str = "随包引擎清单已损坏。请重新安装完整的 NekoOffice 包。";
const ZH_INCOMPATIBLE: &str =
    "随包引擎与此应用版本不匹配。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。";
const ZH_RESOURCE_INVALID: &str =
    "随包引擎文件未通过完整性检查。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。";
const ZH_STOPPED: &str = "引擎检查未能完成便已停止。引擎功能保持禁用；请重试检查。";
const ZH_CANCELLED: &str = "引擎检查已取消。引擎功能保持禁用；准备好后请重试检查。";
const ROOT_UNAVAILABLE: &str = "The bundled engine folder could not be opened. Reinstall NekoOffice from a complete package, then retry.";
const ROOT_UNSAFE: &str = "The bundled engine folder could not be opened safely because of an unsafe path. Reinstall NekoOffice from a complete package, then retry.";
const ROOT_PERMISSION: &str = "The bundled engine folder could not be read because permission was denied. Check the installation permissions, then retry.";
const TOO_LARGE: &str = "The bundled engine manifest is larger than the supported limit. Reinstall NekoOffice from a complete package.";
const ZH_ROOT_UNAVAILABLE: &str =
    "无法打开随包引擎文件夹。请重新安装完整的 NekoOffice 包，然后重试。";
const ZH_ROOT_UNSAFE: &str =
    "随包引擎文件夹因路径不安全而无法安全打开。请重新安装完整的 NekoOffice 包，然后重试。";
const ZH_ROOT_PERMISSION: &str = "无法读取随包引擎文件夹：权限被拒绝。请检查安装权限，然后重试。";
const ZH_TOO_LARGE: &str = "随包引擎清单超过支持的大小上限。请重新安装完整的 NekoOffice 包。";

fn immediate_run(
    outcome: EngineCheckOutcome,
) -> Vec<Vec<(nekooffice_engine_pack::EngineId, Step)>> {
    vec![script(
        Step::Immediate(outcome.clone()),
        Step::Immediate(outcome),
    )]
}

fn wait_until(
    app: &mut nsh_testing::Headless,
    mut condition: impl FnMut(&nsh_testing::Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if condition(app) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn valid_pack_renders_on_home_and_settings_and_retry_runs_next_generation() -> Result<(), String> {
    let (checker, plan) = scripted_plan(vec![
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
    ]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    wait_text(&mut app, "id:engine-status-home-tex-status", PACK_MATCHED)?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-label",
        "Office engine",
    )?;
    wait_text(&mut app, "id:engine-status-home-tex-label", "TeX engine")?;
    assert!(app.screen().matches("id:engine-status-home-retry")?);
    assert!(!app.screen().matches("id:engine-status-home-cancel")?);
    assert_eq!(checker.begins(), 1);
    let first_checks = checker.checks();
    assert_eq!(first_checks.len(), 2);
    assert!(first_checks.iter().all(|(run, _)| *run == 1));
    for selector in [
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-new-latex",
        "id:note-home-open-disk-file",
        "id:note-home-open-file",
    ] {
        assert!(
            app.screen().matches(selector)?,
            "{selector} must stay present"
        );
    }

    app.press("id:engine-status-home-retry")?;
    wait_until(
        &mut app,
        |_| checker.begins() == 2,
        "second engine generation",
    )?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    let checks = checker.checks();
    assert_eq!(checks.len(), 4);
    assert!(checks[2..].iter().all(|(run, _)| *run == 2));

    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text(
        &mut app,
        "id:engine-status-settings-office-status",
        PACK_MATCHED,
    )?;
    wait_text(
        &mut app,
        "id:engine-status-settings-tex-status",
        PACK_MATCHED,
    )?;
    assert!(app.screen().matches("id:engine-status-settings-retry")?);
    assert!(!app.screen().matches("id:engine-status-settings-cancel")?);
    Ok(())
}

#[test]
fn home_disabled_container_does_not_disable_engine_retry() -> Result<(), String> {
    let (checker, plan) = scripted_plan(vec![
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
    ]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    assert!(!app.screen().enabled("id:note-home-open-file")?);
    assert!(app.screen().enabled("id:engine-status-home-retry")?);
    app.press("id:engine-status-home-retry")?;
    wait_until(
        &mut app,
        |_| checker.begins() == 2,
        "retry while home open pending",
    )?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    Ok(())
}

#[test]
fn state_messages_are_exact_for_failure_outcomes() -> Result<(), String> {
    let cases = [
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing),
            MISSING,
            ZH_MISSING,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Unsupported)),
            ROOT_UNSUPPORTED,
            ZH_ROOT_UNSUPPORTED,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Unavailable)),
            ROOT_UNAVAILABLE,
            ZH_ROOT_UNAVAILABLE,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::UnsafePath)),
            ROOT_UNSAFE,
            ZH_ROOT_UNSAFE,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(
                EngineRootFailure::PermissionDenied,
            )),
            ROOT_PERMISSION,
            ZH_ROOT_PERMISSION,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(
                ManifestDecodeError::TooLarge {
                    actual: 3,
                    limit: 2,
                },
            )),
            TOO_LARGE,
            ZH_TOO_LARGE,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryUnreadable),
            UNREADABLE,
            ZH_UNREADABLE,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(
                ManifestDecodeError::InvalidJson,
            )),
            CORRUPT,
            ZH_CORRUPT,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Incompatible(
                Incompatibility::TargetMismatch {
                    expected: TargetId::parse("linux-x86_64").unwrap(),
                    found: TargetId::parse("other-target").unwrap(),
                },
            )),
            INCOMPATIBLE,
            ZH_INCOMPATIBLE,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(
                nekooffice_engine_pack::ResourceValidationFailure::SizeMismatch {
                    engine: office_id(),
                    resource: ResourceId::parse("r1").unwrap(),
                    expected: 1,
                    actual: 2,
                },
            )),
            RESOURCE_INVALID,
            ZH_RESOURCE_INVALID,
        ),
        (
            EngineCheckOutcome::Failed(EngineStartupFailure::Stopped),
            STOPPED,
            ZH_STOPPED,
        ),
        (EngineCheckOutcome::Cancelled, CANCELLED, ZH_CANCELLED),
    ];
    for (outcome, expected, expected_zh) in cases {
        let (_checker, plan) = scripted_plan(immediate_run(outcome));
        let ready = start_ready_app(plan)?;
        let mut app = ready.app;
        wait_text(&mut app, "id:engine-status-home-office-status", expected)?;
        wait_text(&mut app, "id:engine-status-home-tex-status", expected)?;
        app.press("id:settings-open")?;
        app.wait_for("id:settings-panel")?;
        wait_text(
            &mut app,
            "id:engine-status-settings-office-status",
            expected,
        )?;
        wait_text(&mut app, "id:engine-status-settings-tex-status", expected)?;
        app.press("id:settings-language-zh-cn")?;
        wait_text(
            &mut app,
            "id:engine-status-settings-office-status",
            expected_zh,
        )?;
        wait_text(
            &mut app,
            "id:engine-status-settings-tex-status",
            expected_zh,
        )?;
        app.press("id:settings-close")?;
        wait_text(&mut app, "id:engine-status-home-office-status", expected_zh)?;
        wait_text(&mut app, "id:engine-status-home-tex-status", expected_zh)?;
    }
    Ok(())
}

#[test]
fn locale_switch_and_narrow_layout_update_without_rerun() -> Result<(), String> {
    let (checker, plan) = scripted_plan(vec![
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
    ]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text(
        &mut app,
        "id:engine-status-settings-office-status",
        PACK_MATCHED,
    )?;
    app.press("id:settings-language-zh-cn")?;
    let zh = "引擎文件与随包清单匹配。此版本不提供 worker 启动握手，因此引擎功能保持禁用。";
    wait_text(&mut app, "id:engine-status-settings-office-status", zh)?;
    wait_text(&mut app, "id:engine-status-settings-tex-status", zh)?;
    assert_eq!(checker.begins(), 1);

    app.set_viewport(nsh_engine::Size::new(
        nsh_engine::Points(420.0),
        nsh_engine::Points(640.0),
    ))?;
    wait_until(
        &mut app,
        |app| {
            app.screen()
                .matches("id:engine-status-settings-retry")
                .unwrap_or(false)
        },
        "settings retry after resize",
    )?;
    app.scroll("id:settings-scroll", nsh_engine::Points(1000.0))?;
    app.next_change(Duration::from_millis(20))?;
    for selector in [
        "id:engine-status-settings",
        "id:engine-status-settings-office-status",
        "id:engine-status-settings-retry",
    ] {
        assert_scroll_reachable(&app, selector, 420.0)?;
    }
    assert_eq!(checker.begins(), 1);
    app.press("id:settings-close")?;
    wait_present(&mut app, "id:engine-status-home")?;
    wait_text(&mut app, "id:engine-status-home-office-status", zh)?;
    app.scroll("id:engine-status-home", nsh_engine::Points(1000.0))?;
    app.next_change(Duration::from_millis(20))?;
    assert_scroll_reachable(&app, "id:engine-status-home", 420.0)?;
    Ok(())
}

#[test]
fn waiting_root_message_is_visible_before_only_after_root_flow() -> Result<(), String> {
    let (_checker, plan) = scripted_plan(vec![script(
        Step::Immediate(valid_outcome()),
        Step::Immediate(valid_outcome()),
    )]);
    let base = TempBase::new("waiting");
    let startup_plan =
        nekooffice_migration::plan_from_environment(nekooffice_migration::StartupEnvironment {
            xdg_data_home: Some(base.path.clone().into_os_string()),
            home: None,
        });
    let props = nekooffice_app::AppProps::new(startup_plan, std::sync::Arc::new(AbsentProbe))
        .with_engine_startup(std::sync::Arc::clone(&plan));
    let mut app = start_headless(props)?;
    wait_text(&mut app, "id:engine-status-home-office-status", WAITING)?;
    wait_text(&mut app, "id:engine-status-home-tex-status", WAITING)?;
    assert!(!app.screen().matches("id:engine-status-home-retry")?);
    assert!(!app.screen().matches("id:engine-status-home-cancel")?);
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text(&mut app, "id:engine-status-settings-office-status", WAITING)?;
    drop(app);

    let base = TempBase::new("waiting-zh");
    let startup_plan =
        nekooffice_migration::plan_from_environment(nekooffice_migration::StartupEnvironment {
            xdg_data_home: Some(base.path.clone().into_os_string()),
            home: None,
        });
    let props = nekooffice_app::AppProps::new(startup_plan, std::sync::Arc::new(AbsentProbe))
        .with_engine_startup(plan);
    let mut app = start_headless_with_locale(props, "zh-CN")?;
    wait_text(&mut app, "id:engine-status-home-office-status", ZH_WAITING)?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text(
        &mut app,
        "id:engine-status-settings-office-status",
        ZH_WAITING,
    )?;
    Ok(())
}
