#![allow(clippy::items_after_test_module)]

//! Deterministic fault injection for the recycle-bin crash/fault matrix.
//! Non-test builds compile every hook to a no-op.

#[cfg(test)]
mod imp {
    use std::cell::RefCell;

    use crate::linux_trash::TrashRefusal;

    #[derive(Default)]
    struct State {
        trace: Option<Vec<String>>,
        scope: Vec<&'static str>,
        crash_at: Option<usize>,
        fail_at: Option<usize>,
        hits: usize,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    struct ScopeGuard;
    impl ScopeGuard {
        fn enter(label: &'static str) -> Self {
            STATE.with(|state| state.borrow_mut().scope.push(label));
            Self
        }
    }
    impl Drop for ScopeGuard {
        fn drop(&mut self) {
            STATE.with(|state| {
                state.borrow_mut().scope.pop();
            });
        }
    }

    pub fn scope<R>(label: &'static str, body: impl FnOnce() -> R) -> R {
        let _guard = ScopeGuard::enter(label);
        body()
    }

    pub fn reset() {
        STATE.with(|state| *state.borrow_mut() = State::default());
    }

    pub fn start_trace() {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.trace = Some(Vec::new());
            state.crash_at = None;
            state.fail_at = None;
            state.hits = 0;
        });
    }

    pub fn take_trace() -> Vec<String> {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.hits = 0;
            state.trace.take().unwrap_or_default()
        })
    }

    pub fn crash_at(index: usize) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.crash_at = Some(index);
            state.fail_at = None;
            state.hits = 0;
        });
    }

    pub fn fail_at(index: usize) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.fail_at = Some(index);
            state.crash_at = None;
            state.hits = 0;
        });
    }

    pub fn clear_faults() {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.crash_at = None;
            state.fail_at = None;
            state.hits = 0;
        });
    }

    pub fn point(name: &'static str) -> Result<(), TrashRefusal> {
        let (label, should_crash, should_fail) = STATE.with(|state| {
            let mut state = state.borrow_mut();
            let index = state.hits;
            state.hits += 1;
            let label = if state.scope.is_empty() {
                name.to_owned()
            } else {
                format!("{}.{}", state.scope.join("."), name)
            };
            let should_crash = state.crash_at == Some(index);
            let should_fail = state.fail_at == Some(index);
            if let Some(trace) = state.trace.as_mut() {
                trace.push(label.clone());
            }
            (label, should_crash, should_fail)
        });
        if should_crash {
            panic!("injected crash at {label}");
        }
        if should_fail {
            return Err(TrashRefusal::Unavailable);
        }
        Ok(())
    }
}

#[cfg(not(test))]
#[allow(dead_code)]
mod imp {
    use crate::linux_trash::TrashRefusal;

    #[inline]
    pub fn scope<R>(_label: &'static str, body: impl FnOnce() -> R) -> R {
        body()
    }
    #[inline]
    pub fn reset() {}
    #[inline]
    pub fn start_trace() {}
    #[inline]
    pub fn take_trace() -> Vec<String> {
        Vec::new()
    }
    #[inline]
    pub fn crash_at(_index: usize) {}
    #[inline]
    pub fn fail_at(_index: usize) {}
    #[inline]
    pub fn clear_faults() {}
    #[inline]
    pub fn point(_name: &'static str) -> Result<(), TrashRefusal> {
        Ok(())
    }
}

#[allow(unused_imports)]
pub(super) use imp::{
    clear_faults, crash_at, fail_at, point, reset, scope, start_trace, take_trace,
};
