//! TeX project baseline UI model: split into baseline rows, member state,
//! binding/prepared model and the blocking worker/failure mapping.

mod baseline;
mod member;
mod model;
mod worker;

#[allow(unused_imports)]
pub(crate) use baseline::{
    TexProjectBaseline, TexProjectBaselineView, TexProjectRow, project_relative_raw_path,
};
#[cfg(test)]
pub(crate) use member::MemberWorkerFailure;
pub(crate) use member::{
    PreparedTexProjectMember, PreparedTexProjectMemberResult, TexProjectMemberOrigin,
    TexProjectMemberPhase, TexProjectMemberUi, member_failure_message,
};
pub(crate) use model::{PreparedTexProject, TexProjectMainBinding, TexProjectUi};
pub(crate) use worker::{
    WorkerFailure, confirm_failure_message, run_project_member_worker, run_project_worker,
};
