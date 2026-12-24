//! Bound-save replacement worker and result settlement.
//!
//! The preflight is always evaluated first; only `MatchesBaseline` may build
//! a replace request and call the independent replacement port.

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileTarget,
};

use super::existing::run_preflight;
use super::replace_state::{BoundWorkerOutcome, bound_worker_feedback};
use super::state::SavePhase;
use crate::note::NoteUi;

pub(super) fn run_bound_worker(
    preflight: &dyn ExistingFileCheckPort,
    check_request: &ExistingFileCheckRequest,
    replace: &dyn ExistingFileReplacePort,
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
    bytes: Vec<u8>,
    cancel: &CancelFlag,
) -> BoundWorkerOutcome {
    let checked = run_preflight(preflight, check_request, cancel);
    if checked != ExistingFileCheckOutcome::MatchesBaseline {
        return BoundWorkerOutcome::Preflight(checked);
    }
    let request =
        match ExistingFileReplaceRequest::new(target, baseline, bytes, check_request.attempt()) {
            Ok(request) => request,
            Err(error) => return BoundWorkerOutcome::ReplaceRequest(error),
        };
    BoundWorkerOutcome::Replace(replace.replace_existing(&request, cancel))
}

impl NoteUi {
    pub(crate) fn finish_bound_save_worker(
        &self,
        attempt: u64,
        result: Result<(u64, BoundWorkerOutcome), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.save_phase.get_untracked() != SavePhase::WorkerRunning
            || self.save_ticket.get_untracked() != Some(attempt)
        {
            return;
        }
        let Some(context) = self.bound_save_context.with(|slot| slot.clone()) else {
            return;
        };
        if context.attempt != attempt {
            return;
        }
        let (panicked, outcome) = match result {
            Ok((worker_attempt, outcome)) if worker_attempt == attempt => (false, Some(outcome)),
            Ok(_) | Err(()) => (true, None),
        };
        let context_current = self.session.with(|session| {
            session.bound_target_matches(context.open, &context.target_id, &context.baseline)
        });
        let unknown = panicked || outcome.as_ref().is_some_and(BoundWorkerOutcome::is_unknown);
        let docs_outcome = if unknown {
            // Unknown results must keep the docs reconcile lock even if the
            // tab state changed while the worker was running.
            SaveOutcome::Unknown
        } else if context_current {
            outcome
                .as_ref()
                .map_or(SaveOutcome::Failed, BoundWorkerOutcome::docs_outcome)
        } else {
            SaveOutcome::Failed
        };
        let new_baseline = if context_current && !panicked {
            outcome
                .as_ref()
                .and_then(BoundWorkerOutcome::new_baseline)
                .cloned()
        } else {
            None
        };
        let completion = self.session.with(|session| {
            session.complete_bound_replace(
                context.docs_ticket,
                docs_outcome,
                &context.baseline,
                new_baseline,
            )
        });
        self.sync();
        let mapped_result = if unknown || context_current {
            completion.result
        } else {
            SaveResult::Stale
        };
        let feedback = bound_worker_feedback(mapped_result, outcome.as_ref(), panicked);
        self.finish_save_result(feedback);
    }
}
