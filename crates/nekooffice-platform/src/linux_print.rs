//! Linux `lp` candidate print-service seam for NKO-119.
//!
//! This reviewed platform seam has no production caller yet. It submits an
//! already-exported PDF copy through a private temporary file; it does not
//! render, preview, choose paper, or complete NKO-125/E-68.

use nekooffice_storage::selected_file::CancelFlag;

use crate::print_service::{
    LP_SUBMIT_TIMEOUT, PrintServiceFailure, PrintServiceOutcome, PrintServicePort,
    PrintServiceRequest, PrintServiceStage, PrintTempCleanup,
};

mod args;
mod runner;
mod source;
mod temp;
mod temp_base;
#[cfg(test)]
mod test_hooks;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use test_hooks::TestHooks;
#[cfg(not(test))]
pub(crate) type TestHooks = ();

pub use args::{LpExitStatus, LpInvocation, LpRunOutcome};
pub use runner::SystemLpCommandRunner;
pub use temp_base::TempBaseError;

pub trait LpCommandRunner: Send + Sync {
    fn run(&self, invocation: &LpInvocation, cancel: &CancelFlag) -> LpRunOutcome;
}

pub struct LinuxLpPrintService<R: LpCommandRunner = SystemLpCommandRunner> {
    runner: R,
    temp_base: Option<temp_base::TempBase>,
    #[cfg(test)]
    pub(crate) hooks: test_hooks::TestHooks,
}

impl LinuxLpPrintService<SystemLpCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemLpCommandRunner::new(),
            temp_base: temp_base::select_system_temp_base_from_env(),
            #[cfg(test)]
            hooks: test_hooks::TestHooks::default(),
        }
    }
}

impl Default for LinuxLpPrintService<SystemLpCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: LpCommandRunner> LinuxLpPrintService<R> {
    pub fn with_runner_and_temp_base(
        runner: R,
        temp_base_path: std::path::PathBuf,
    ) -> Result<Self, TempBaseError> {
        Ok(Self {
            runner,
            temp_base: Some(temp_base::validate_injected_base(&temp_base_path)?),
            #[cfg(test)]
            hooks: test_hooks::TestHooks::default(),
        })
    }

    fn hooks(&self) -> &TestHooks {
        #[cfg(test)]
        {
            &self.hooks
        }
        #[cfg(not(test))]
        {
            &()
        }
    }
}

impl<R: LpCommandRunner> PrintServicePort for LinuxLpPrintService<R> {
    fn print_pdf(&self, request: &PrintServiceRequest, cancel: &CancelFlag) -> PrintServiceOutcome {
        if cancel.is_cancelled() {
            return PrintServiceOutcome::Cancelled {
                cleanup: PrintTempCleanup::NotNeeded,
            };
        }
        let Some(base) = self.temp_base.as_ref() else {
            return PrintServiceOutcome::Failed {
                stage: PrintServiceStage::CopyToPrivateTemp,
                reason: PrintServiceFailure::TempUnavailable,
                cleanup: PrintTempCleanup::NotNeeded,
            };
        };
        let hooks = self.hooks();
        let source_result = source::open_source(request.exported_pdf(), hooks);
        if cancel.is_cancelled() {
            return PrintServiceOutcome::Cancelled {
                cleanup: PrintTempCleanup::NotNeeded,
            };
        }
        let mut source = match source_result {
            Ok(file) => file,
            Err(failure) => return source::map_source_failure(failure),
        };
        let created = temp::create(base, hooks);
        let mut job = match created {
            Ok(job) => job,
            Err(error) => {
                return PrintServiceOutcome::Failed {
                    stage: PrintServiceStage::CopyToPrivateTemp,
                    reason: error.reason,
                    cleanup: error.cleanup,
                };
            }
        };
        let copied = {
            let temp_file = job.file_mut();
            source::copy_source(&mut source, temp_file, cancel, hooks)
        };
        drop(source);
        if let Err(failure) = copied {
            let cleanup = job.cleanup(hooks);
            return source::map_copy_failure(failure, cleanup);
        }
        job.close_file();
        if cancel.is_cancelled() {
            let cleanup = job.cleanup(hooks);
            return PrintServiceOutcome::Cancelled { cleanup };
        }
        let invocation = LpInvocation::new(
            job.path(),
            request.job_title().map(str::to_owned),
            request.printer().map(str::to_owned),
            LP_SUBMIT_TIMEOUT,
        );
        let run_outcome = self.runner.run(&invocation, cancel);
        let cleanup = job.cleanup(hooks);
        runner::map_run_outcome(run_outcome, cleanup)
    }
}
