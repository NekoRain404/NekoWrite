//! Test-only fault/cancel/action injection at OS boundaries. All state is
//! thread-local and a guard clears it on drop, so tests never leak faults.

use rustix::io::Errno;
use std::cell::RefCell;

pub(super) use super::Fault;

type Action = Box<dyn FnMut()>;

#[derive(Default)]
struct State {
    errno: Option<(Fault, Errno)>,
    action: Option<(Fault, Action)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub(super) struct FaultGuard;

impl Drop for FaultGuard {
    fn drop(&mut self) {
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            state.errno = None;
            state.action = None;
        });
    }
}

pub(super) fn inject_errno(point: Fault, error: Errno) -> FaultGuard {
    STATE.with(|cell| cell.borrow_mut().errno = Some((point, error)));
    FaultGuard
}

pub(super) fn inject_action(point: Fault, action: impl FnMut() + 'static) -> FaultGuard {
    STATE.with(|cell| cell.borrow_mut().action = Some((point, Box::new(action))));
    FaultGuard
}

pub(super) fn errno<T>(point: Fault, f: impl FnOnce() -> Result<T, Errno>) -> Result<T, Errno> {
    let injected = STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match &state.errno {
            Some((at, error)) if *at == point => {
                let error = *error;
                state.errno = None;
                Some(error)
            }
            _ => None,
        }
    });
    if let Some(error) = injected {
        return Err(error);
    }
    f()
}

pub(super) fn action(point: Fault) {
    let run = STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match &mut state.action {
            Some((at, action)) if *at == point => {
                let mut action = std::mem::replace(action, Box::new(|| {}));
                state.action = None;
                Some(std::mem::replace(&mut action, Box::new(|| {})))
            }
            _ => None,
        }
    });
    if let Some(mut action) = run {
        action();
    }
}
