use super::states::{Gate, Step, script, scripted_plan};
use super::support::*;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use nekooffice_app::engine_startup::EngineCheckOutcome;
use nekooffice_migration::fresh_root::{CancelFlag as RootCancelFlag, FreshRootRequest};
use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, VerificationGeneration, VerifiedRoot,
    VerifiedRootOutcome, VerifiedRootPort,
};

struct StaleCheckPort {
    inner: LinuxVerifiedRootPort,
    force_stale: Arc<AtomicBool>,
}

impl StaleCheckPort {
    fn new(force_stale: Arc<AtomicBool>) -> Self {
        Self {
            inner: LinuxVerifiedRootPort::new(),
            force_stale,
        }
    }
}

impl VerifiedRootPort for StaleCheckPort {
    fn create_fresh(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &RootCancelFlag,
    ) -> VerifiedRootOutcome {
        self.inner.create_fresh(request, generation, cancel)
    }

    fn verify_existing(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &RootCancelFlag,
    ) -> VerifiedRootOutcome {
        self.inner.verify_existing(request, generation, cancel)
    }

    fn check_current(&self, root: &VerifiedRoot) -> RootCurrentState {
        if self.force_stale.load(std::sync::atomic::Ordering::SeqCst) {
            RootCurrentState::Stale
        } else {
            self.inner.check_current(root)
        }
    }
}

const PACK_MATCHED: &str = "Engine files match the bundled manifest. Worker startup is not available in this build, so engine features stay disabled.";
const CHECKING: &str = "Checking bundled engine files…";
const CANCELLED: &str =
    "Engine check was cancelled. Engine features stay disabled; retry the check when ready.";
const WAITING: &str =
    "Engine check starts after the data folder is ready. Engine features stay disabled for now.";
const CHECKING_ZH: &str = "正在检查随包引擎文件…";

fn wait_until(
    app: &mut nsh_testing::Headless,
    mut condition: impl FnMut(&nsh_testing::Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if condition(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn concurrent_checks_observe_cancel_and_retry_uses_new_generation() -> Result<(), String> {
    let gate = Gate::new();
    let block = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: true,
        outcome: valid_outcome(),
    };
    let (checker, plan) = scripted_plan(vec![
        script(block.clone(), block),
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
    ]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    wait_text(&mut app, "id:engine-status-home-tex-status", CHECKING)?;
    assert!(app.screen().matches("id:engine-status-home-cancel")?);
    assert!(!app.screen().matches("id:engine-status-home-retry")?);
    assert_eq!(checker.begins(), 1);
    // Both workers share one generation run (`Arc::ptr_eq`), one run id,
    // and one CancelFlag clone family.
    assert!(checker.checks_share_run(0));
    assert!(checker.checks().iter().all(|(run, _)| *run == 1));
    assert_eq!(checker.live_runs(), 1);
    let flags = checker.cancels();
    assert_eq!(flags.len(), 2);
    assert!(flags.iter().all(|flag| !flag.is_cancelled()));

    app.press("id:engine-status-home-cancel")?;
    assert!(gate.wait_cancelled(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CANCELLED)?;
    wait_text(&mut app, "id:engine-status-home-tex-status", CANCELLED)?;
    assert_eq!(checker.begins(), 1);
    assert!(flags.iter().all(|flag| flag.is_cancelled()));

    app.press("id:engine-status-home-retry")?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    wait_text(&mut app, "id:engine-status-home-tex-status", PACK_MATCHED)?;
    assert_eq!(checker.begins(), 2);
    let checks = checker.checks();
    assert_eq!(checks.len(), 4);
    assert_eq!(checks.iter().filter(|(run, _)| *run == 1).count(), 2);
    assert_eq!(checks.iter().filter(|(run, _)| *run == 2).count(), 2);
    let flags = checker.cancels();
    assert_eq!(flags.len(), 4);
    assert!(flags[..2].iter().all(|flag| flag.is_cancelled()));
    assert!(flags[2..].iter().all(|flag| !flag.is_cancelled()));
    // The old generation's run (and the finished retry run) are released:
    // Weak upgrades all fail once the workers return.
    wait_until(&mut app, |_| checker.live_runs() == 0, "old runs released")?;
    let _ = gate;
    Ok(())
}

#[test]
fn late_old_generation_result_does_not_overwrite_new_generation() -> Result<(), String> {
    let gate = Gate::new();
    let old = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: false,
        outcome: valid_outcome(),
    };
    let (checker, plan) = scripted_plan(vec![
        script(old.clone(), old),
        script(
            Step::Immediate(valid_outcome()),
            Step::Immediate(valid_outcome()),
        ),
    ]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    app.press("id:engine-status-home-cancel")?;
    wait_text(&mut app, "id:engine-status-home-office-status", CANCELLED)?;
    app.press("id:engine-status-home-retry")?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    assert_eq!(checker.begins(), 2);

    gate.release();
    std::thread::sleep(Duration::from_millis(40));
    let _ = app.next_change(Duration::from_millis(20));
    assert_eq!(
        view_text(&app, "id:engine-status-home-office-status"),
        PACK_MATCHED
    );
    wait_until(
        &mut app,
        |_| checker.checks().len() >= 4,
        "old checks released",
    )?;
    wait_until(&mut app, |_| checker.live_runs() == 0, "old runs released")?;
    Ok(())
}

#[test]
fn root_loss_resets_terminal_entries_and_old_completion_is_ignored() -> Result<(), String> {
    let gate = Gate::new();
    let old = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: false,
        outcome: valid_outcome(),
    };
    let (checker, plan) = scripted_plan(vec![script(old.clone(), old)]);
    let force_stale = Arc::new(AtomicBool::new(false));
    let ready = start_ready_app_with_port(
        plan,
        Arc::new(StaleCheckPort::new(Arc::clone(&force_stale))),
    )?;
    let mut app = ready.app;
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    wait_present(&mut app, "id:root-recheck")?;
    force_stale.store(true, std::sync::atomic::Ordering::SeqCst);
    app.press("id:root-recheck")?;
    wait_present(&mut app, "id:root-invalid-status")?;
    app.press("id:data-location-close")?;
    wait_text(&mut app, "id:engine-status-home-office-status", WAITING)?;
    wait_text(&mut app, "id:engine-status-home-tex-status", WAITING)?;
    assert!(!app.screen().matches("id:engine-status-home-retry")?);

    gate.release();
    wait_until(
        &mut app,
        |_| checker.live_runs() == 0,
        "root loss old runs released",
    )?;
    let _ = app.next_change(Duration::from_millis(20));
    assert_eq!(
        view_text(&app, "id:engine-status-home-office-status"),
        WAITING
    );
    let _ = EngineCheckOutcome::Cancelled;
    Ok(())
}

#[test]
fn actual_window_close_disposes_engine_and_late_result_does_not_publish() -> Result<(), String> {
    let gate = Gate::new();
    let old = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: false,
        outcome: valid_outcome(),
    };
    let (checker, plan) = scripted_plan(vec![script(old.clone(), old)]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    app.press_window_close("main")?;
    assert!(app.window_state("main")?.is_none());
    let flags = checker.cancels();
    assert_eq!(flags.len(), 2);
    assert!(
        flags.iter().all(|flag| flag.is_cancelled()),
        "actual window teardown must cancel the active generation"
    );
    gate.release();
    wait_until(
        &mut app,
        |_| checker.live_runs() == 0,
        "closed run released",
    )?;
    let _ = app.next_change(Duration::from_millis(20));
    assert!(
        app.screen().texts().is_empty(),
        "late completion after dispose must not republish into a closed window"
    );
    assert!(app.window_state("main")?.is_none());
    Ok(())
}

#[test]
fn blocked_and_cancelled_window_close_keep_engine_controls_alive() -> Result<(), String> {
    let gate = Gate::new();
    let block = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: true,
        outcome: valid_outcome(),
    };
    let (checker, plan) = scripted_plan(vec![
        script(block.clone(), block),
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
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;

    // A live close prompt blocks the window close early; engine Cancel and
    // Retry must stay alive because disposal only follows real teardown.
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press_window_close("main")?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!app.screen().enabled("id:note-home-new-md")?);
    assert!(app.screen().enabled("id:engine-status-home-cancel")?);
    app.press("id:engine-status-home-cancel")?;
    assert!(gate.wait_cancelled(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CANCELLED)?;
    app.press("id:engine-status-home-retry")?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    assert_eq!(checker.begins(), 2);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    // The close prompt created by the window close is cancellable too.
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:engine-status-home-retry")?;
    wait_until(
        &mut app,
        |_| checker.begins() == 3,
        "retry after cancelled window close",
    )?;
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        PACK_MATCHED,
    )?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    Ok(())
}

#[test]
fn checking_status_renders_in_english_and_chinese_on_both_surfaces() -> Result<(), String> {
    let gate = Gate::new();
    let block = Step::Blocked {
        gate: Arc::clone(&gate),
        cancel_aware: true,
        outcome: valid_outcome(),
    };
    let (_checker, plan) = scripted_plan(vec![script(block.clone(), block)]);
    let ready = start_ready_app(plan)?;
    let mut app = ready.app;
    assert!(gate.wait_entered(2, Duration::from_secs(5)));
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING)?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text(
        &mut app,
        "id:engine-status-settings-office-status",
        CHECKING,
    )?;
    app.press("id:settings-language-zh-cn")?;
    wait_text(
        &mut app,
        "id:engine-status-settings-office-status",
        CHECKING_ZH,
    )?;
    wait_text(
        &mut app,
        "id:engine-status-settings-tex-status",
        CHECKING_ZH,
    )?;
    app.press("id:settings-close")?;
    wait_text(&mut app, "id:engine-status-home-office-status", CHECKING_ZH)?;
    wait_text(&mut app, "id:engine-status-home-tex-status", CHECKING_ZH)?;
    gate.release();
    wait_text(
        &mut app,
        "id:engine-status-home-office-status",
        "引擎文件与随包清单匹配。此版本不提供 worker 启动握手，因此引擎功能保持禁用。",
    )?;
    Ok(())
}
