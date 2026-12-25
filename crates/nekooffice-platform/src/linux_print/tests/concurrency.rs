use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nekooffice_storage::selected_file::CancelFlag;

use super::*;
use crate::print_service::{
    PrintServiceOutcome, PrintServicePort, PrintServiceRequest, PrintTempCleanup,
};

struct BarrierState {
    entered: usize,
    max_entered: usize,
}

struct BarrierRunner {
    state: Arc<(Mutex<BarrierState>, Condvar)>,
    paths: Arc<Mutex<Vec<PathBuf>>>,
}

impl BarrierRunner {
    fn new() -> Self {
        Self {
            state: Arc::new((
                Mutex::new(BarrierState {
                    entered: 0,
                    max_entered: 0,
                }),
                Condvar::new(),
            )),
            paths: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl LpCommandRunner for BarrierRunner {
    fn run(&self, invocation: &LpInvocation, _cancel: &CancelFlag) -> LpRunOutcome {
        let (lock, condition) = &*self.state;
        let mut state = lock.lock().unwrap();
        state.entered += 1;
        state.max_entered = state.max_entered.max(state.entered);
        condition.notify_all();
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.entered < 2 {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (next, _) = condition.wait_timeout(state, deadline - now).unwrap();
            state = next;
        }
        drop(state);
        self.paths
            .lock()
            .unwrap()
            .push(invocation.temp_pdf().to_path_buf());
        success_outcome()
    }
}

#[test]
fn two_requests_are_inside_runner_simultaneously_with_distinct_temp_dirs() {
    let dir = TestDir::new("concurrency-barrier");
    let base = dir.path();
    let source_a = write_source(base, "a.pdf", b"aaaa");
    let source_b = write_source(base, "b.pdf", b"bbbb");
    let runner = BarrierRunner::new();
    let state = Arc::clone(&runner.state);
    let paths = Arc::clone(&runner.paths);
    let svc = Arc::new(
        LinuxLpPrintService::with_runner_and_temp_base(runner, base.to_path_buf()).expect("base"),
    );
    let service_a = Arc::clone(&svc);
    let service_b = Arc::clone(&svc);
    let request_a = request(&source_a);
    let request_b = request(&source_b);
    let thread_a = thread::spawn(move || service_a.print_pdf(&request_a, &CancelFlag::new()));
    let thread_b = thread::spawn(move || service_b.print_pdf(&request_b, &CancelFlag::new()));
    let outcome_a = thread_a.join().unwrap();
    let outcome_b = thread_b.join().unwrap();
    assert!(matches!(
        outcome_a,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Cleaned,
            ..
        }
    ));
    assert!(matches!(
        outcome_b,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Cleaned,
            ..
        }
    ));
    assert_eq!(state.0.lock().unwrap().max_entered, 2);
    let paths = paths.lock().unwrap();
    assert_eq!(paths.len(), 2);
    assert_ne!(paths[0].parent(), paths[1].parent());
    assert!(paths.iter().all(|path| !path.exists()));
    assert_source_unchanged(&source_a, b"aaaa");
    assert_source_unchanged(&source_b, b"bbbb");
}

#[test]
fn cancelled_request_does_not_affect_other_request() {
    let dir = TestDir::new("concurrency-cancel");
    let base = dir.path();
    let source_a = write_source(base, "a.pdf", b"aaaa");
    let source_b = write_source(base, "b.pdf", b"bbbb");
    let runner = FakeRunner::one(success_outcome());
    let svc = Arc::new(service(runner.clone(), base));
    let cancel = CancelFlag::new();
    cancel.cancel();
    let service_b = Arc::clone(&svc);
    let request_a = PrintServiceRequest::new(source_a, Some("a"), None).unwrap();
    let request_b = PrintServiceRequest::new(source_b, Some("b"), None).unwrap();
    let thread_a = thread::spawn(move || svc.print_pdf(&request_a, &cancel));
    let thread_b = thread::spawn(move || service_b.print_pdf(&request_b, &CancelFlag::new()));
    assert!(matches!(
        thread_a.join().unwrap(),
        PrintServiceOutcome::Cancelled {
            cleanup: PrintTempCleanup::NotNeeded
        }
    ));
    assert!(matches!(
        thread_b.join().unwrap(),
        PrintServiceOutcome::Submitted { .. }
    ));
    assert_eq!(runner.calls().len(), 1);
}
