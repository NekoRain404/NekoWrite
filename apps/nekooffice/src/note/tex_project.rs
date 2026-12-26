//! TeX project baseline UI model: split into the pure model and the blocking
//! worker/failure mapping.

mod model;
mod worker;

#[allow(unused_imports)]
pub(crate) use model::TexProjectBaseline;
pub(crate) use model::{
    PreparedTexProject, TexProjectBaselineView, TexProjectMainBinding, TexProjectRow, TexProjectUi,
};
pub(crate) use worker::{WorkerFailure, confirm_failure_message, run_project_worker};
