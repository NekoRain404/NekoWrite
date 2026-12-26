//! Scripted codec/file ports and gates for failure, stale and concurrency tests.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFileCreation, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nekooffice_writer::{DocFileFormat, WriterCodecError, WriterCodecPort, WriterPreview};

use super::fixtures::TempDir;

pub(crate) struct Gate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl Gate {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    pub(crate) fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = next;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }

    pub(crate) fn release(&self) {
        let mut state = self.state.lock().expect("gate");
        state.1 = true;
        self.ready.notify_all();
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodecCall {
    pub(crate) format: DocFileFormat,
    pub(crate) bytes_len: usize,
    pub(crate) max_chars: usize,
}

#[derive(Clone)]
pub(crate) enum CodecStep {
    Return(Result<WriterPreview, WriterCodecError>),
    Panic,
    Wait(Arc<Gate>, Result<WriterPreview, WriterCodecError>),
}

pub(crate) struct ScriptedCodec {
    script: Mutex<VecDeque<CodecStep>>,
    calls: Mutex<Vec<CodecCall>>,
}

impl ScriptedCodec {
    pub(crate) fn new(steps: Vec<CodecStep>) -> Arc<Self> {
        Arc::new(Self {
            script: Mutex::new(steps.into()),
            calls: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn calls(&self) -> Vec<CodecCall> {
        self.calls.lock().expect("codec calls").clone()
    }

    pub(crate) fn call_count(&self) -> usize {
        self.calls.lock().expect("codec calls").len()
    }
}

impl WriterCodecPort for ScriptedCodec {
    fn preview(
        &self,
        format: DocFileFormat,
        bytes: &[u8],
        max_chars: usize,
    ) -> Result<WriterPreview, WriterCodecError> {
        self.calls.lock().expect("codec calls").push(CodecCall {
            format,
            bytes_len: bytes.len(),
            max_chars,
        });
        let step = self
            .script
            .lock()
            .expect("codec script")
            .pop_front()
            .unwrap_or_else(|| {
                CodecStep::Return(Ok(WriterPreview {
                    text: String::new(),
                    truncated: false,
                }))
            });
        match step {
            CodecStep::Return(result) => result,
            CodecStep::Panic => panic!("scripted codec panic"),
            CodecStep::Wait(gate, result) => {
                gate.enter_and_wait();
                result
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WriteCall {
    pub(crate) leaf: String,
    pub(crate) target: OsString,
    pub(crate) bytes: Vec<u8>,
    pub(crate) attempt: u64,
}

#[derive(Clone)]
pub(crate) enum WriteStep {
    Creation(SelectedFileCreation),
    Panic,
    Wait(Arc<Gate>, SelectedFileCreation),
}

pub(crate) struct ScriptedFilePort {
    script: Mutex<VecDeque<WriteStep>>,
    calls: Mutex<Vec<WriteCall>>,
}

impl ScriptedFilePort {
    pub(crate) fn new(steps: Vec<WriteStep>) -> Arc<Self> {
        Arc::new(Self {
            script: Mutex::new(steps.into()),
            calls: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn calls(&self) -> Vec<WriteCall> {
        self.calls.lock().expect("write calls").clone()
    }
}

impl SelectedFilePort for ScriptedFilePort {
    fn write_new_file(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome {
        let creation = self.write_new_file_with_baseline(request, cancel);
        if creation.created_baseline().is_some() {
            SelectedFileWriteOutcome::Created
        } else {
            creation
                .not_created_outcome()
                .unwrap_or(SelectedFileWriteOutcome::Unconfirmed)
        }
    }

    fn write_new_file_with_baseline(
        &self,
        request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileCreation {
        self.calls.lock().expect("write calls").push(WriteCall {
            leaf: request.target().leaf_str().to_owned(),
            target: request.target().as_os_str().to_os_string(),
            bytes: request.bytes().to_vec(),
            attempt: request.attempt(),
        });
        let step = self
            .script
            .lock()
            .expect("write script")
            .pop_front()
            .expect("scripted write step");
        match step {
            WriteStep::Creation(creation) => creation,
            WriteStep::Panic => panic!("scripted file port panic"),
            WriteStep::Wait(gate, creation) => {
                gate.enter_and_wait();
                creation
            }
        }
    }
}

pub(crate) fn real_created(format: DocFileFormat) -> SelectedFileCreation {
    let dir = TempDir::new("baseline").expect("baseline dir");
    let path = dir.file(match format {
        DocFileFormat::Docx => "baseline.docx",
        DocFileFormat::Odt => "baseline.odt",
    });
    let target = match format {
        DocFileFormat::Docx => SelectedFileTarget::new_docx(path.clone().into_os_string()),
        DocFileFormat::Odt => SelectedFileTarget::new_odt(path.clone().into_os_string()),
    }
    .expect("baseline target");
    let request =
        SelectedFileWriteRequest::new(target, b"baseline".to_vec(), 1).expect("baseline request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let _ = std::fs::remove_file(&path);
    creation
}

pub(crate) fn not_created(outcome: SelectedFileWriteOutcome) -> SelectedFileCreation {
    SelectedFileCreation::not_created(outcome)
}
