//! Create-only first-save UI, state and flow split into view/state/flow.

mod existing;
mod flow;
mod replace;
mod replace_state;
mod state;
#[cfg(test)]
pub(crate) mod test_ports;
mod view;

pub(crate) use existing::BoundSaveContext;
#[cfg(test)]
pub(crate) use state::BOUND_SAVE_NO_BASELINE;
#[cfg(test)]
pub(crate) use state::SAVE_STATE_CHANGED_TEXT;
pub(crate) use state::save_extension_matches;
pub(crate) use state::{
    CLOSE_SAVE_BOUND_REASON, CLOSE_SAVE_PENDING, CLOSE_SAVE_RECONCILING,
    CLOSE_SAVE_TARGETLESS_REASON, SaveContext, SavePhase,
};
pub(crate) use view::save_controls;
