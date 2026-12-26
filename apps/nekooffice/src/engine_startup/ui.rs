//! Reactive engine startup handle and per-generation worker orchestration.

use std::sync::Arc;

use nekooffice_engine_pack::{CancelFlag, EngineId};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::model::{
    EngineCapabilityState, EngineCheckOutcome, EngineStartupCheckRun, EngineStartupFailure,
    EngineStartupGeneration, EngineStartupPlan, EngineStartupSnapshot, EngineStartupTarget,
};
use super::state::{CompleteResult, EngineStartupCommand, EngineStartupState};

/// The runtime keeps the current generation's worker run and the plan; the
/// handle stays Copy because all mutable state lives in `Stored`.
struct Runtime {
    plan: Arc<EngineStartupPlan>,
    state: EngineStartupState,
    active_run: Option<Arc<dyn EngineStartupCheckRun>>,
}

#[derive(Clone, Copy)]
pub(crate) struct EngineStartupUi {
    snapshot: Signal<EngineStartupSnapshot>,
    runtime: Stored<Runtime>,
    task_owner: Owner,
}

impl EngineStartupUi {
    pub(crate) fn new(plan: Arc<EngineStartupPlan>) -> Self {
        let state = EngineStartupState::new(plan.targets().to_vec());
        let snapshot = signal(state.snapshot());
        Self {
            snapshot,
            runtime: stored(Runtime {
                plan,
                state,
                active_run: None,
            }),
            task_owner: Owner::current(),
        }
    }

    pub(crate) fn snapshot_signal(&self) -> Signal<EngineStartupSnapshot> {
        self.snapshot
    }

    pub(crate) fn capability_for(&self, engine: &EngineId) -> EngineCapabilityState {
        // Read reactively so rows rendered inside `each` follow generation
        // changes rather than keeping the capability seen at row creation.
        self.snapshot.get().capability_for(engine)
    }

    pub(crate) fn root_ready_changed(&self, ready: bool) {
        self.apply(|state| state.root_ready_changed(ready));
    }

    pub(crate) fn retry(&self) {
        self.apply(|state| state.retry());
    }

    pub(crate) fn cancel(&self) {
        self.apply(|state| state.cancel());
    }

    pub(crate) fn dispose(&self) {
        self.runtime.with(|runtime| {
            let _ = runtime.state.dispose();
            runtime.active_run = None;
        });
    }

    fn apply(&self, transition: impl FnOnce(&mut EngineStartupState) -> EngineStartupCommand) {
        let previous = self.snapshot.get_untracked();
        let (command, snapshot) = self.runtime.with(|runtime| {
            let command = transition(&mut runtime.state);
            let snapshot = runtime.state.snapshot();
            match &command {
                EngineStartupCommand::Start { .. } => {
                    let run = runtime.plan.begin_run();
                    runtime.active_run = Some(run);
                }
                EngineStartupCommand::Cancel { cancel } => {
                    debug_assert!(cancel.is_cancelled());
                    runtime.active_run = None;
                }
                EngineStartupCommand::None => {
                    if snapshot != previous {
                        runtime.active_run = None;
                    }
                }
            }
            (command, snapshot)
        });
        let changed = snapshot != previous
            || matches!(
                command,
                EngineStartupCommand::Start { .. } | EngineStartupCommand::Cancel { .. }
            );
        if changed {
            self.snapshot.set(snapshot);
        }
        if let EngineStartupCommand::Start {
            generation,
            targets,
            cancel,
        } = command
        {
            let run = self
                .runtime
                .with(|runtime| runtime.active_run.as_ref().map(Arc::clone));
            if let Some(run) = run {
                self.spawn_workers(run, generation, targets, cancel);
            }
        }
    }

    fn spawn_workers(
        &self,
        run: Arc<dyn EngineStartupCheckRun>,
        generation: EngineStartupGeneration,
        targets: Vec<EngineStartupTarget>,
        cancel: CancelFlag,
    ) {
        for target in targets {
            let worker_run = Arc::clone(&run);
            let worker_cancel = cancel.clone();
            let engine = target.engine().clone();
            let worker = blocking(move || worker_run.check(&target, &worker_cancel));
            let ui = *self;
            self.task_owner.run(move || {
                spawn(async move {
                    let outcome = match worker.await {
                        Ok(outcome) => outcome,
                        Err(_) => EngineCheckOutcome::Failed(EngineStartupFailure::Stopped),
                    };
                    ui.complete(generation, &engine, outcome);
                });
            });
        }
    }

    fn complete(
        &self,
        generation: EngineStartupGeneration,
        engine: &EngineId,
        outcome: EngineCheckOutcome,
    ) {
        let snapshot = self.runtime.with(|runtime| {
            match runtime.state.complete(generation, engine, outcome) {
                CompleteResult::Stale => None,
                CompleteResult::Accepted { finished } => {
                    if finished {
                        runtime.active_run = None;
                    }
                    Some(runtime.state.snapshot())
                }
            }
        });
        if let Some(snapshot) = snapshot {
            self.snapshot.set(snapshot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_startup::{
        EngineCheckOutcome, EngineStartupCheckRun, EngineStartupChecker, EngineStartupPlan,
        EngineStartupTarget,
    };
    use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteUi, SavePhase, home_section};
    use crate::route::HOME_ROUTE_ID;
    use crate::startup_migration::{
        unavailable_existing_file_port, unavailable_selected_file_port,
        unavailable_selected_file_read_port,
    };
    use nsh_core::element::Root;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static BEGINS: AtomicUsize = AtomicUsize::new(0);

    struct ProbeChecker;
    struct ProbeRun;

    impl EngineStartupChecker for ProbeChecker {
        fn begin_run(&self) -> Arc<dyn EngineStartupCheckRun> {
            BEGINS.fetch_add(1, Ordering::SeqCst);
            Arc::new(ProbeRun)
        }
    }

    impl EngineStartupCheckRun for ProbeRun {
        fn check(
            &self,
            _target: &EngineStartupTarget,
            cancel: &nekooffice_engine_pack::CancelFlag,
        ) -> EngineCheckOutcome {
            while !cancel.is_cancelled() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            EngineCheckOutcome::Cancelled
        }
    }

    fn probe_note(source: usize) -> NoteUi {
        let note = NoteUi::new(
            NoteSeed::default(),
            false,
            0,
            signal(false),
            NoteFilePorts::new(
                unavailable_selected_file_port(),
                unavailable_existing_file_port(),
                unavailable_selected_file_read_port(),
            ),
            signal(None),
            signal(HOME_ROUTE_ID),
        );
        match source {
            0 => {
                let open = note
                    .session
                    .with(|session| session.new_note(NoteKind::Md))
                    .expect("note");
                let generation = note
                    .session
                    .with(|session| session.mount_editor(open))
                    .expect("mount");
                note.session
                    .with(|session| session.edit_from_editor(open, generation, None, "draft"))
                    .expect("edit");
                note.sync();
                let _ = note
                    .session
                    .with(|session| session.begin_close_tab(open))
                    .expect("prompt");
                note.sync();
            }
            1 => note.save_phase.set(SavePhase::DialogPending),
            2 => note.trash_loading.set(true),
            _ => note.open_pending.set(true),
        }
        note
    }

    fn probe(source: usize) -> impl IntoElement {
        let plan = Arc::new(
            EngineStartupPlan::with_checker(
                Arc::new(ProbeChecker),
                super::super::profile::slice_targets().expect("targets"),
            )
            .expect("plan"),
        );
        let ui = EngineStartupUi::new(plan);
        ui.root_ready_changed(true);
        let note = probe_note(source).with_engine_startup(Some(ui));
        nsh_core::element::desktop::window()
            .id("main")
            .title("engine disabled source probe")
            .content(move || home_section(note))
    }

    #[component]
    fn PromptProbe() -> impl IntoElement {
        probe(0)
    }
    #[component]
    fn SavePendingProbe() -> impl IntoElement {
        probe(1)
    }
    #[component]
    fn TrashBusyProbe() -> impl IntoElement {
        probe(2)
    }
    #[component]
    fn OpenPendingProbe() -> impl IntoElement {
        probe(3)
    }

    fn start_probe(root: Root) -> Result<Headless, String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(root)
        };
        Headless::start(config).map_err(|error| error.to_string())
    }

    #[test]
    fn engine_controls_stay_independent_of_home_disabled_sources() -> Result<(), String> {
        for root in [
            Root::of::<PromptProbe>(),
            Root::of::<SavePendingProbe>(),
            Root::of::<TrashBusyProbe>(),
            Root::of::<OpenPendingProbe>(),
        ] {
            let mut app = start_probe(root)?;
            app.wait_for("id:engine-status-home-cancel")?;
            assert!(!app.screen().enabled("id:note-home-new-md")?);
            assert!(app.screen().enabled("id:engine-status-home-cancel")?);
            let before = BEGINS.load(Ordering::SeqCst);
            app.press("id:engine-status-home-cancel")?;
            app.wait_for("id:engine-status-home-retry")?;
            assert_eq!(BEGINS.load(Ordering::SeqCst), before);
            assert!(app.screen().enabled("id:engine-status-home-retry")?);
            app.press("id:engine-status-home-retry")?;
            app.wait_for("id:engine-status-home-cancel")?;
            assert_eq!(BEGINS.load(Ordering::SeqCst), before + 1);
            app.press("id:engine-status-home-cancel")?;
            app.wait_for("id:engine-status-home-retry")?;
        }
        Ok(())
    }
}
