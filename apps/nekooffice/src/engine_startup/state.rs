//! Pure engine startup state machine with per-generation cancellation.

use nekooffice_engine_pack::{CancelFlag, EngineId};

use super::model::{
    EngineCheckOutcome, EnginePackStatus, EngineStartupEntry, EngineStartupFailure,
    EngineStartupGeneration, EngineStartupSnapshot, EngineStartupTarget,
};

pub(crate) enum EngineStartupCommand {
    None,
    Start {
        generation: EngineStartupGeneration,
        targets: Vec<EngineStartupTarget>,
        cancel: CancelFlag,
    },
    Cancel {
        cancel: CancelFlag,
    },
}

pub(crate) enum CompleteResult {
    Stale,
    Accepted { finished: bool },
}

/// One generation owns exactly one `CancelFlag` (in `active`); every start or
/// retry allocates a new one and old completions are rejected once `active`
/// is cleared or replaced.
struct ActiveGeneration {
    generation: EngineStartupGeneration,
    cancel: CancelFlag,
}

pub(crate) struct EngineStartupState {
    targets: Vec<EngineStartupTarget>,
    root_ready: bool,
    alive: bool,
    last_generation: u64,
    current_generation: Option<EngineStartupGeneration>,
    active: Option<ActiveGeneration>,
    entries: Vec<EnginePackStatus>,
}

impl EngineStartupState {
    pub(crate) fn new(targets: Vec<EngineStartupTarget>) -> Self {
        Self::with_last_generation(targets, 0)
    }

    #[cfg(test)]
    pub(crate) fn with_last_generation_seed(
        targets: Vec<EngineStartupTarget>,
        last_used: u64,
    ) -> Self {
        Self::with_last_generation(targets, last_used)
    }

    fn with_last_generation(targets: Vec<EngineStartupTarget>, last_used: u64) -> Self {
        let entries = vec![EnginePackStatus::WaitingForDataRoot; targets.len()];
        Self {
            targets,
            root_ready: false,
            alive: true,
            last_generation: last_used,
            current_generation: None,
            active: None,
            entries,
        }
    }

    pub(crate) fn root_ready_changed(&mut self, ready: bool) -> EngineStartupCommand {
        if !self.alive {
            return EngineStartupCommand::None;
        }
        if ready {
            if self.root_ready {
                return EngineStartupCommand::None;
            }
            self.root_ready = true;
            self.start_new_generation()
        } else {
            if !self.root_ready {
                return EngineStartupCommand::None;
            }
            self.root_ready = false;
            let cancel = self.active.take().map(|active| {
                active.cancel.cancel();
                active.cancel
            });
            self.current_generation = None;
            self.entries = vec![EnginePackStatus::WaitingForDataRoot; self.targets.len()];
            match cancel {
                Some(cancel) => EngineStartupCommand::Cancel { cancel },
                None => EngineStartupCommand::None,
            }
        }
    }

    pub(crate) fn retry(&mut self) -> EngineStartupCommand {
        if !self.alive || !self.root_ready || self.active.is_some() {
            return EngineStartupCommand::None;
        }
        self.start_new_generation()
    }

    pub(crate) fn cancel(&mut self) -> EngineStartupCommand {
        if !self.alive {
            return EngineStartupCommand::None;
        }
        let Some(active) = self.active.take() else {
            return EngineStartupCommand::None;
        };
        active.cancel.cancel();
        let generation = active.generation;
        for entry in &mut self.entries {
            if matches!(entry, EnginePackStatus::Checking { generation: current } if *current == generation)
            {
                *entry = EnginePackStatus::Cancelled { generation };
            }
        }
        self.current_generation = Some(generation);
        EngineStartupCommand::Cancel {
            cancel: active.cancel,
        }
    }

    pub(crate) fn dispose(&mut self) -> EngineStartupCommand {
        if !self.alive {
            return EngineStartupCommand::None;
        }
        self.alive = false;
        let Some(active) = self.active.take() else {
            return EngineStartupCommand::None;
        };
        active.cancel.cancel();
        // Disposal is teardown only: do not mutate the snapshot that the
        // closed window no longer publishes, and reject late completions.
        EngineStartupCommand::Cancel {
            cancel: active.cancel,
        }
    }

    pub(crate) fn complete(
        &mut self,
        generation: EngineStartupGeneration,
        engine: &EngineId,
        outcome: EngineCheckOutcome,
    ) -> CompleteResult {
        if !self.alive {
            return CompleteResult::Stale;
        }
        let Some(active) = self.active.as_ref() else {
            return CompleteResult::Stale;
        };
        if active.generation != generation {
            return CompleteResult::Stale;
        }
        let Some(index) = self
            .targets
            .iter()
            .position(|target| target.engine() == engine)
        else {
            return CompleteResult::Stale;
        };
        if !matches!(
            self.entries[index],
            EnginePackStatus::Checking { generation: current } if current == generation
        ) {
            return CompleteResult::Stale;
        }
        self.entries[index] = match outcome {
            EngineCheckOutcome::Valid { version, build_id } => EnginePackStatus::Valid {
                generation,
                version,
                build_id,
            },
            EngineCheckOutcome::Cancelled => EnginePackStatus::Cancelled { generation },
            EngineCheckOutcome::Failed(failure) => EnginePackStatus::Failed {
                generation: Some(generation),
                failure,
            },
        };
        let finished = !self
            .entries
            .iter()
            .any(|entry| matches!(entry, EnginePackStatus::Checking { .. }));
        if finished {
            self.active = None;
            self.current_generation = Some(generation);
        }
        CompleteResult::Accepted { finished }
    }

    pub(crate) fn snapshot(&self) -> EngineStartupSnapshot {
        let entries = self
            .targets
            .iter()
            .zip(self.entries.iter())
            .map(|(target, status)| {
                EngineStartupEntry::new(target.engine().clone(), target.label(), status.clone())
            })
            .collect();
        EngineStartupSnapshot::new(self.current_generation, self.root_ready, entries)
    }

    fn start_new_generation(&mut self) -> EngineStartupCommand {
        let Some(next_raw) = self.last_generation.checked_add(1) else {
            self.fail_exhausted();
            return EngineStartupCommand::None;
        };
        let Some(generation) = EngineStartupGeneration::new(next_raw) else {
            self.fail_exhausted();
            return EngineStartupCommand::None;
        };
        self.last_generation = next_raw;
        let cancel = CancelFlag::new();
        self.active = Some(ActiveGeneration {
            generation,
            cancel: cancel.clone(),
        });
        self.current_generation = Some(generation);
        self.entries = vec![EnginePackStatus::Checking { generation }; self.targets.len()];
        EngineStartupCommand::Start {
            generation,
            targets: self.targets.clone(),
            cancel,
        }
    }

    fn fail_exhausted(&mut self) {
        self.active = None;
        self.current_generation = None;
        self.entries = vec![
            EnginePackStatus::Failed {
                generation: None,
                failure: EngineStartupFailure::Exhausted,
            };
            self.targets.len()
        ];
    }
}
