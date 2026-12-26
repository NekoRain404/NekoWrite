//! Test-only fault/cancel/delay injection at OS boundaries.
//!
//! All state is thread-local and cleared by a guard on drop, so tests never
//! leak faults. Production builds use the no-op `NoFaults` seam instead and
//! never read environment variables or global state.

use std::cell::RefCell;
use std::time::Duration;

use rustix::io::Errno;

use super::Point;

type Action = Box<dyn FnMut()>;

#[derive(Default)]
struct State {
    errno: Option<(Point, Errno)>,
    action: Option<(Point, usize, Action)>,
    delay: Option<(Point, Duration)>,
    events: Vec<Point>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub(super) struct SeamGuard;

impl Drop for SeamGuard {
    fn drop(&mut self) {
        STATE.with(|cell| *cell.borrow_mut() = State::default());
    }
}

pub(super) fn reset() {
    STATE.with(|cell| *cell.borrow_mut() = State::default());
}

pub(super) fn inject_errno(point: Point, error: Errno) -> SeamGuard {
    STATE.with(|cell| cell.borrow_mut().errno = Some((point, error)));
    SeamGuard
}

pub(super) fn inject_action(point: Point, action: impl FnMut() + 'static) -> SeamGuard {
    inject_action_nth(point, 1, action)
}

/// Trigger `action` only on the `nth` one-based visit to `point`; earlier
/// visits still record an event so tests can target later phases.
pub(super) fn inject_action_nth(
    point: Point,
    nth: usize,
    action: impl FnMut() + 'static,
) -> SeamGuard {
    STATE.with(|cell| cell.borrow_mut().action = Some((point, nth.max(1), Box::new(action))));
    SeamGuard
}

pub(super) fn inject_delay(point: Point, delay: Duration) -> SeamGuard {
    STATE.with(|cell| cell.borrow_mut().delay = Some((point, delay)));
    SeamGuard
}

pub(super) fn hits(point: Point) -> usize {
    STATE.with(|cell| {
        cell.borrow()
            .events
            .iter()
            .filter(|event| **event == point)
            .count()
    })
}

fn fire(point: Point) {
    let (action, delay) = STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.events.push(point);
        let delay = match state.delay {
            Some((at, delay)) if at == point => {
                state.delay = None;
                Some(delay)
            }
            _ => None,
        };
        let at_point = matches!(state.action.as_ref(), Some((at, _, _)) if *at == point);
        let due =
            matches!(state.action.as_ref(), Some((at, count, _)) if *at == point && *count <= 1);
        let action = if due {
            state.action.take().map(|(_, _, action)| action)
        } else {
            if at_point && let Some((_, remaining, _)) = state.action.as_mut() {
                *remaining -= 1;
            }
            None
        };
        (action, delay)
    });
    if let Some(delay) = delay {
        std::thread::sleep(delay);
    }
    if let Some(mut action) = action {
        action();
    }
}

pub(super) fn errno<T>(point: Point, f: impl FnOnce() -> Result<T, Errno>) -> Result<T, Errno> {
    fire(point);
    let injected = STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match state.errno {
            Some((at, error)) if at == point => {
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

pub(super) fn action(point: Point) {
    fire(point);
}
