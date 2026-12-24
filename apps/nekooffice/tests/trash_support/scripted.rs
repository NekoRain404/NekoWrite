//! Scripted real recycle-bin provider wrapper for unknown/retry tests.

use std::sync::{Arc, Mutex};

use nekooffice_app::startup_migration::root_session::TrashProvider;
use nekooffice_platform::trash::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashCaptureUnknown, TrashCaptured,
    TrashDeleteOutcome, TrashListOutcome, TrashPort, TrashRecoverOutcome, TrashRefusal,
    TrashRestoreOutcome, TrashRetireOutcome, TrashRootEpoch, TrashState,
};
use nekooffice_platform::{CancelFlag, VerifiedRoot};

use super::{Gate, entry_info};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RetireMode {
    Real,
    UnknownAfterReal,
    UnknownDropCapture,
}

struct RealState {
    retire_mode: RetireMode,
    retire_gate: Option<Arc<Gate>>,
    recover_gate: Option<Arc<Gate>>,
    undecided_lists: usize,
    attention_lists: usize,
    attention_reason: String,
    recover_refused: bool,
    capture_unknown: bool,
    entry_id: Option<String>,
    entry_name: String,
    retire_calls: usize,
    recover_calls: usize,
    list_calls: usize,
}

#[derive(Clone)]
pub struct ScriptedRealProvider {
    retire_mode: RetireMode,
    state: Arc<Mutex<RealState>>,
}

impl ScriptedRealProvider {
    pub fn new(retire_mode: RetireMode) -> Self {
        Self {
            retire_mode,
            state: Arc::new(Mutex::new(RealState {
                retire_mode,
                retire_gate: None,
                recover_gate: None,
                undecided_lists: 0,
                attention_lists: 0,
                attention_reason: String::new(),
                recover_refused: false,
                capture_unknown: false,
                entry_id: None,
                entry_name: String::new(),
                retire_calls: 0,
                recover_calls: 0,
                list_calls: 0,
            })),
        }
    }

    pub fn block_retire(&self, gate: Arc<Gate>) {
        self.state.lock().unwrap().retire_gate = Some(gate);
    }

    pub fn block_first_recover(&self, gate: Arc<Gate>) {
        self.state.lock().unwrap().recover_gate = Some(gate);
    }

    pub fn undecided_lists(&self, count: usize) {
        self.state.lock().unwrap().undecided_lists = count;
    }

    pub fn attention_lists(&self, count: usize, reason: &str) {
        let mut state = self.state.lock().unwrap();
        state.attention_lists = count;
        state.attention_reason = reason.to_owned();
    }

    pub fn refuse_recover(&self) {
        self.state.lock().unwrap().recover_refused = true;
    }

    pub fn unknown_capture_after_real(&self) {
        self.state.lock().unwrap().capture_unknown = true;
    }

    pub fn retire_calls(&self) -> usize {
        self.state.lock().unwrap().retire_calls
    }

    pub fn recover_calls(&self) -> usize {
        self.state.lock().unwrap().recover_calls
    }

    pub fn list_calls(&self) -> usize {
        self.state.lock().unwrap().list_calls
    }
}

impl TrashProvider for ScriptedRealProvider {
    fn open(&self, root: &VerifiedRoot, _epoch: TrashRootEpoch) -> Option<Box<dyn TrashPort>> {
        Some(Box::new(ScriptedRealPort {
            inner: root.trash_port(),
            state: Arc::clone(&self.state),
            retire_mode: self.retire_mode,
        }))
    }
}

struct ScriptedRealPort {
    inner: Box<dyn TrashPort>,
    state: Arc<Mutex<RealState>>,
    retire_mode: RetireMode,
}

impl TrashPort for ScriptedRealPort {
    fn contains_target(&self, target: &nekooffice_platform::SelectedFileTarget) -> bool {
        self.inner.contains_target(target)
    }
    fn capture(&self, request: TrashCaptureRequest, cancel: &CancelFlag) -> TrashCaptureOutcome {
        let unknown_capture = self.state.lock().unwrap().capture_unknown;
        let target = request.target.clone();
        let outcome = self.inner.capture(request, cancel);
        if unknown_capture && let TrashCaptureOutcome::Captured(captured) = outcome {
            let unknown = TrashCaptureUnknown {
                entry_id: captured.entry_id().to_owned(),
                target,
                source: captured.meta().source.clone(),
                payload_sha256: captured.meta().payload_sha256.clone(),
            };
            drop(captured);
            return TrashCaptureOutcome::Unknown(unknown);
        }
        outcome
    }
    fn retire(&self, captured: TrashCaptured, cancel: &CancelFlag) -> TrashRetireOutcome {
        let (gate, calls) = {
            let mut state = self.state.lock().unwrap();
            state.retire_calls += 1;
            (state.retire_gate.take(), state.retire_calls)
        };
        let _ = calls;
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        match self.retire_mode {
            RetireMode::Real => self.inner.retire(captured, cancel),
            RetireMode::UnknownAfterReal => {
                let id = captured.entry_id().to_owned();
                let name = captured.meta().display_name.clone();
                let outcome = self.inner.retire(captured, cancel);
                let mut state = self.state.lock().unwrap();
                state.entry_id = Some(id);
                state.entry_name = name;
                if outcome == TrashRetireOutcome::Retired {
                    TrashRetireOutcome::Unknown
                } else {
                    outcome
                }
            }
            RetireMode::UnknownDropCapture => {
                let id = captured.entry_id().to_owned();
                let name = captured.meta().display_name.clone();
                drop(captured);
                let mut state = self.state.lock().unwrap();
                state.entry_id = Some(id);
                state.entry_name = name;
                TrashRetireOutcome::Unknown
            }
        }
    }
    fn restore(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashRestoreOutcome {
        self.inner.restore(entry_id, root_epoch, cancel)
    }
    fn delete_permanently(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashDeleteOutcome {
        self.inner.delete_permanently(entry_id, root_epoch, cancel)
    }
    fn list(&self, root_epoch: TrashRootEpoch) -> TrashListOutcome {
        let scripted = {
            let mut state = self.state.lock().unwrap();
            state.list_calls += 1;
            let id = state.entry_id.clone().unwrap_or_default();
            let name = state.entry_name.clone();
            if state.attention_lists > 0 {
                state.attention_lists -= 1;
                Some((
                    id,
                    name,
                    TrashState::NeedsAttention,
                    state.attention_reason.clone(),
                ))
            } else if state.undecided_lists > 0 {
                state.undecided_lists -= 1;
                Some((id, name, TrashState::RetireIntent, String::new()))
            } else {
                None
            }
        };
        if let Some((id, name, state, reason)) = scripted {
            let attention = (state == TrashState::NeedsAttention).then_some(reason);
            return TrashListOutcome::Listed(vec![entry_info(
                &id,
                &name,
                state,
                false,
                false,
                attention.as_deref(),
                None,
            )]);
        }
        self.inner.list(root_epoch)
    }
    fn recover(&self, root_epoch: TrashRootEpoch) -> TrashRecoverOutcome {
        let (refused, gate) = {
            let mut state = self.state.lock().unwrap();
            state.recover_calls += 1;
            (state.recover_refused, state.recover_gate.take())
        };
        if refused {
            return TrashRecoverOutcome::Refused(TrashRefusal::Unavailable);
        }
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        self.inner.recover(root_epoch)
    }
}
