//! Shared fake history access for integration tests that exercise bound save.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

use nekooffice_app::startup_migration::root_session::{HistoryAccess, HistoryGuard};
use nekooffice_platform::CancelFlag;
use nekooffice_platform::save_history::{
    HistoryCaptureOutcome, HistoryCaptureRequest, HistoryCleanupOutcome, HistoryConfirmOutcome,
    HistoryConfirmRequest, HistoryDiscardRequest, HistoryListOutcome, HistoryListRequest,
    HistoryProtectOutcome, HistoryProtectRequest, HistoryReadOutcome, HistoryReadRequest,
    HistoryReconcileOutcome, HistoryReconcileRequest, HistoryRootEpoch, HistoryVersionSummary,
    SaveHistoryPort, StagedHistory,
};

#[derive(Default)]
struct State {
    captures: VecDeque<HistoryCaptureOutcome>,
    confirms: VecDeque<HistoryConfirmOutcome>,
    reconciles: VecDeque<HistoryReconcileOutcome>,
    lists: VecDeque<HistoryListOutcome>,
    reads: VecDeque<HistoryReadOutcome>,
    capture_calls: usize,
    confirm_calls: usize,
    discard_calls: usize,
    list_calls: usize,
    read_calls: usize,
    reconcile_calls: usize,
    read_gate: Option<Arc<HistoryGate>>,
    reconcile_gate: Option<Arc<HistoryGate>>,
    list_gate: Option<Arc<HistoryGate>>,
}

pub(super) struct HistoryGate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl HistoryGate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    pub(super) fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.1 = true;
        self.ready.notify_all();
    }

    pub(super) fn wait_entered(&self, timeout: std::time::Duration) -> bool {
        let mut state = self.state.lock().expect("gate lock");
        let deadline = std::time::Instant::now() + timeout;
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
                return false;
            };
            let (guard, _) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
        }
        true
    }
}

#[derive(Clone, Default)]
pub(super) struct FakeHistory {
    state: Arc<Mutex<State>>,
    root_epoch: Option<HistoryRootEpoch>,
    unavailable: Arc<std::sync::atomic::AtomicBool>,
}

impl FakeHistory {
    pub(super) fn default_success() -> Self {
        Self::default()
    }

    pub(super) fn push_capture(&self, outcome: HistoryCaptureOutcome) {
        self.state
            .lock()
            .expect("history lock")
            .captures
            .push_back(outcome);
    }

    pub(super) fn push_confirm(&self, outcome: HistoryConfirmOutcome) {
        self.state
            .lock()
            .expect("history lock")
            .confirms
            .push_back(outcome);
    }

    pub(super) fn capture_calls(&self) -> usize {
        self.state.lock().expect("history lock").capture_calls
    }

    pub(super) fn confirm_calls(&self) -> usize {
        self.state.lock().expect("history lock").confirm_calls
    }

    pub(super) fn discard_calls(&self) -> usize {
        self.state.lock().expect("history lock").discard_calls
    }

    pub(super) fn list_calls(&self) -> usize {
        self.state.lock().expect("history lock").list_calls
    }

    pub(super) fn read_calls(&self) -> usize {
        self.state.lock().expect("history lock").read_calls
    }

    pub(super) fn reconcile_calls(&self) -> usize {
        self.state.lock().expect("history lock").reconcile_calls
    }

    pub(super) fn push_list(&self, outcome: HistoryListOutcome) {
        self.state
            .lock()
            .expect("history lock")
            .lists
            .push_back(outcome);
    }

    pub(super) fn push_read(&self, outcome: HistoryReadOutcome) {
        self.state
            .lock()
            .expect("history lock")
            .reads
            .push_back(outcome);
    }

    pub(super) fn push_reconcile(&self, outcome: HistoryReconcileOutcome) {
        self.state
            .lock()
            .expect("history lock")
            .reconciles
            .push_back(outcome);
    }

    pub(super) fn block_next_read(&self, gate: Arc<HistoryGate>) {
        self.state.lock().expect("history lock").read_gate = Some(gate);
    }

    pub(super) fn block_next_list(&self, gate: Arc<HistoryGate>) {
        self.state.lock().expect("history lock").list_gate = Some(gate);
    }

    pub(super) fn block_next_reconcile(&self, gate: Arc<HistoryGate>) {
        self.state.lock().expect("history lock").reconcile_gate = Some(gate);
    }
}

fn default_staged(request: &HistoryCaptureRequest) -> StagedHistory {
    StagedHistory {
        document_key: nekooffice_platform::save_history::HistoryDocumentKey::new("fake-doc")
            .expect("doc"),
        path_key: nekooffice_platform::save_history::HistoryPathKey::new("fake-path")
            .expect("path"),
        binding_id: nekooffice_platform::save_history::HistoryBindingId::new("fake-binding")
            .expect("binding"),
        version_id: nekooffice_platform::save_history::HistoryVersionId::new(
            "00000000000000000001-00000000000000000000000000000000",
        )
        .expect("version"),
        sequence: 1,
        old_fingerprint: request.baseline.content().clone(),
        candidate_fingerprint: request.candidate_fingerprint.clone(),
        bytes_len: 0,
        captured_at_ms: request.captured_at_ms,
        target: request.target.clone(),
    }
}

impl SaveHistoryPort for FakeHistory {
    fn capture_old_version(
        &self,
        request: &HistoryCaptureRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCaptureOutcome {
        let mut state = self.state.lock().expect("history lock");
        state.capture_calls += 1;
        state
            .captures
            .pop_front()
            .unwrap_or_else(|| HistoryCaptureOutcome::Staged(default_staged(request)))
    }

    fn confirm_published(
        &self,
        _request: &HistoryConfirmRequest,
        _cancel: &CancelFlag,
    ) -> HistoryConfirmOutcome {
        let mut state = self.state.lock().expect("history lock");
        state.confirm_calls += 1;
        state
            .confirms
            .pop_front()
            .unwrap_or(HistoryConfirmOutcome::Committed { pruned: 0 })
    }

    fn discard_unpublished(
        &self,
        _request: &HistoryDiscardRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCleanupOutcome {
        self.state.lock().expect("history lock").discard_calls += 1;
        HistoryCleanupOutcome::Discarded
    }

    fn protect_unreconciled(
        &self,
        _request: &HistoryProtectRequest,
        _cancel: &CancelFlag,
    ) -> HistoryProtectOutcome {
        HistoryProtectOutcome::Protected
    }

    fn reconcile(
        &self,
        _request: &HistoryReconcileRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReconcileOutcome {
        let (gate, outcome) = {
            let mut state = self.state.lock().expect("history lock");
            state.reconcile_calls += 1;
            let gate = state.reconcile_gate.take();
            let outcome = state
                .reconciles
                .pop_front()
                .unwrap_or(HistoryReconcileOutcome::Reconciled);
            (gate, outcome)
        };
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        outcome
    }

    fn list(&self, _request: &HistoryListRequest, _cancel: &CancelFlag) -> HistoryListOutcome {
        let (gate, outcome) = {
            let mut state = self.state.lock().expect("history lock");
            state.list_calls += 1;
            let gate = state.list_gate.take();
            let outcome = state
                .lists
                .pop_front()
                .unwrap_or_else(|| HistoryListOutcome::Listed(Vec::<HistoryVersionSummary>::new()));
            (gate, outcome)
        };
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        outcome
    }

    fn read_version(
        &self,
        _request: &HistoryReadRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReadOutcome {
        let (gate, outcome) = {
            let mut state = self.state.lock().expect("history lock");
            state.read_calls += 1;
            let gate = state.read_gate.take();
            let outcome = state
                .reads
                .pop_front()
                .unwrap_or(HistoryReadOutcome::NotFound);
            (gate, outcome)
        };
        if let Some(gate) = gate {
            gate.enter_and_wait();
        }
        outcome
    }
}

struct FakeGuard {
    history: FakeHistory,
    epoch: HistoryRootEpoch,
}

impl HistoryGuard for FakeGuard {
    fn port(&self) -> &dyn SaveHistoryPort {
        &self.history
    }

    fn root_epoch(&self) -> HistoryRootEpoch {
        self.epoch
    }
}

impl HistoryAccess for FakeHistory {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        if self.unavailable.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        Some(Box::new(FakeGuard {
            history: self.clone(),
            epoch: self
                .root_epoch
                .unwrap_or_else(|| HistoryRootEpoch::new(1).expect("epoch")),
        }))
    }
}

pub(super) fn fake_history() -> Arc<FakeHistory> {
    Arc::new(FakeHistory::default_success())
}
