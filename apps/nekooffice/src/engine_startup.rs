//! NKO-130 minimal engine startup check, state and recovery copy.

mod model;
mod panel_copy;
mod profile;
mod state;
mod ui;

pub(crate) mod home_panel;
pub(crate) mod settings_section;
pub(crate) mod wiring;

#[cfg(target_os = "linux")]
mod linux_checker;

#[cfg(test)]
mod tests_checker;
#[cfg(test)]
mod tests_state;

pub use model::{
    EngineCapabilityState, EngineCheckOutcome, EngineDisabledReason, EnginePackStatus,
    EngineRootFailure, EngineStartupCheckRun, EngineStartupChecker, EngineStartupEntry,
    EngineStartupFailure, EngineStartupGeneration, EngineStartupPlan, EngineStartupPlanError,
    EngineStartupSnapshot, EngineStartupTarget, EngineStartupTargetError,
};

pub(crate) use home_panel::home_panel;
pub(crate) use settings_section::settings_section;
pub(crate) use ui::EngineStartupUi;

#[cfg(target_os = "linux")]
pub(crate) fn production_plan(
    package_root: Option<std::path::PathBuf>,
) -> Result<EngineStartupPlan, EngineStartupPlanError> {
    EngineStartupPlan::from_package_root(package_root, profile::slice_targets()?)
}
