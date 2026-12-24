use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_app::startup_migration::root_session::{
    install_test_settings_port, remove_test_settings_port,
};
use nekooffice_platform::settings::{
    SettingsBytes, SettingsCancelFlag, SettingsFileBaseline, SettingsFilePort, SettingsFileRefusal,
    SettingsReadOutcome, SettingsWriteOutcome, SettingsWriteRequest,
};

#[derive(Clone)]
pub(super) struct Gate {
    state: Arc<(Mutex<(bool, bool)>, Condvar)>,
}

impl Gate {
    pub(super) fn new() -> Self {
        Self {
            state: Arc::new((Mutex::new((false, false)), Condvar::new())),
        }
    }

    pub(super) fn enter_and_wait(&self) {
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        state.0 = true;
        cv.notify_all();
        while !state.1 {
            state = cv.wait(state).expect("gate wait");
        }
    }

    pub(super) fn release(&self) {
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        state.1 = true;
        cv.notify_all();
    }

    pub(super) fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, result) = cv.wait_timeout(state, left).expect("gate wait");
            state = next;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }
}

pub(super) struct ReleaseOnDrop(pub(super) Gate);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[derive(Clone)]
pub(super) enum ReadReply {
    Absent,
    Present {
        bytes: Vec<u8>,
        baseline: SettingsFileBaseline,
    },
    Refused(SettingsFileRefusal),
    Indeterminate,
}

impl ReadReply {
    fn into_outcome(self) -> SettingsReadOutcome {
        match self {
            Self::Absent => SettingsReadOutcome::Absent,
            Self::Present { bytes, baseline } => SettingsReadOutcome::Present {
                bytes: SettingsBytes::new(bytes).expect("settings bytes"),
                baseline,
            },
            Self::Refused(reason) => SettingsReadOutcome::Refused(reason),
            Self::Indeterminate => SettingsReadOutcome::Indeterminate,
        }
    }
}

#[derive(Clone)]
pub(super) enum WriteReply {
    Created(SettingsFileBaseline),
    Replaced(SettingsFileBaseline),
    Refused(SettingsFileRefusal),
    Unknown,
}

impl WriteReply {
    fn into_outcome(self) -> SettingsWriteOutcome {
        match self {
            Self::Created(baseline) => SettingsWriteOutcome::Created { baseline },
            Self::Replaced(baseline) => SettingsWriteOutcome::Replaced { baseline },
            Self::Refused(reason) => SettingsWriteOutcome::Refused(reason),
            Self::Unknown => SettingsWriteOutcome::Unknown,
        }
    }
}

#[derive(Clone)]
pub(super) struct ReadStep {
    pub(super) gate: Option<Gate>,
    pub(super) reply: ReadReply,
}

#[derive(Clone)]
pub(super) struct WriteStep {
    pub(super) gate: Option<Gate>,
    pub(super) reply: WriteReply,
}

impl ReadStep {
    pub(super) fn immediate(reply: ReadReply) -> Self {
        Self { gate: None, reply }
    }
}

impl WriteStep {
    pub(super) fn immediate(reply: WriteReply) -> Self {
        Self { gate: None, reply }
    }
}

pub(super) struct WriteCall {
    pub(super) request: SettingsWriteRequest,
    pub(super) cancel: SettingsCancelFlag,
}

struct FakeState {
    reads: Mutex<VecDeque<ReadStep>>,
    writes: Mutex<VecDeque<WriteStep>>,
    read_calls: Mutex<Vec<()>>,
    write_calls: Mutex<Vec<WriteCall>>,
    ready: Condvar,
}

#[derive(Clone)]
pub(super) struct FakeSettingsPort {
    state: Arc<FakeState>,
}

impl FakeSettingsPort {
    pub(super) fn new(reads: Vec<ReadStep>, writes: Vec<WriteStep>) -> Self {
        Self {
            state: Arc::new(FakeState {
                reads: Mutex::new(reads.into()),
                writes: Mutex::new(writes.into()),
                read_calls: Mutex::new(Vec::new()),
                write_calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        }
    }

    pub(super) fn install(&self, epoch: u64) -> FakeLease {
        let port = self.clone();
        install_test_settings_port(
            epoch,
            Arc::new(move || Box::new(port.clone()) as Box<dyn SettingsFilePort>),
        );
        FakeLease {
            epochs: vec![epoch],
        }
    }

    pub(super) fn read_count(&self) -> usize {
        self.state.read_calls.lock().expect("read calls").len()
    }

    pub(super) fn write_count(&self) -> usize {
        self.state.write_calls.lock().expect("write calls").len()
    }

    pub(super) fn writes(&self) -> Vec<WriteCall> {
        self.state
            .write_calls
            .lock()
            .expect("write calls")
            .iter()
            .map(|call| WriteCall {
                request: call.request.clone(),
                cancel: call.cancel.clone(),
            })
            .collect()
    }

    pub(super) fn wait_reads(&self, expected: usize, timeout: Duration) -> bool {
        self.wait_count(&self.state.read_calls, expected, timeout)
    }

    pub(super) fn wait_writes(&self, expected: usize, timeout: Duration) -> bool {
        self.wait_count(&self.state.write_calls, expected, timeout)
    }

    fn wait_count<T>(&self, list: &Mutex<Vec<T>>, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut calls = list.lock().expect("calls");
        while calls.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, result) = self
                .state
                .ready
                .wait_timeout(calls, left)
                .expect("calls wait");
            calls = next;
            if result.timed_out() && calls.len() < expected {
                return false;
            }
        }
        true
    }
}

pub(super) struct FakeLease {
    epochs: Vec<u64>,
}

impl Drop for FakeLease {
    fn drop(&mut self) {
        for epoch in &self.epochs {
            remove_test_settings_port(*epoch);
        }
    }
}

impl SettingsFilePort for FakeSettingsPort {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SettingsReadOutcome {
        self.state.read_calls.lock().expect("read calls").push(());
        self.state.ready.notify_all();
        let step = self
            .state
            .reads
            .lock()
            .expect("reads")
            .pop_front()
            .expect("scripted read step");
        if let Some(gate) = step.gate {
            gate.enter_and_wait();
        }
        step.reply.into_outcome()
    }

    fn write(
        &self,
        request: SettingsWriteRequest,
        cancel: &SettingsCancelFlag,
    ) -> SettingsWriteOutcome {
        self.state
            .write_calls
            .lock()
            .expect("write calls")
            .push(WriteCall {
                request,
                cancel: cancel.clone(),
            });
        self.state.ready.notify_all();
        let step = self
            .state
            .writes
            .lock()
            .expect("writes")
            .pop_front()
            .expect("scripted write step");
        if let Some(gate) = step.gate {
            gate.enter_and_wait();
        }
        step.reply.into_outcome()
    }
}

pub(super) fn baseline(seed: u64) -> SettingsFileBaseline {
    SettingsFileBaseline::from_parts(
        7,
        seed,
        1000,
        0o100600,
        1,
        32,
        format!("sig-{seed}"),
        [seed as u8; 32],
    )
}

pub(super) fn document_bytes(choice: nekooffice_platform::settings::ColorSchemeChoice) -> Vec<u8> {
    nekooffice_platform::settings::SettingsDocument::default()
        .with_color_scheme(choice)
        .encode()
        .expect("encode")
        .into_bytes()
}
