//! Optional engine startup UI construction and disposal helper.

use std::sync::Arc;

use super::model::EngineStartupPlan;
use super::ui::EngineStartupUi;

pub(crate) fn build(plan: Option<Arc<EngineStartupPlan>>) -> Option<EngineStartupUi> {
    plan.map(EngineStartupUi::new)
}

pub(crate) fn dispose(ui: Option<EngineStartupUi>) {
    if let Some(ui) = ui {
        ui.dispose();
    }
}
