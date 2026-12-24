//! Minimal authorized root hand-off: checked snapshot, confirmation, single
//! worker authorization, persistent ready/invalid surfaces and RootSession.

mod flow;
mod state;

#[cfg(test)]
pub(crate) use state::VerifiedRootSnapshot;
pub(crate) use state::VerifiedRootState;
