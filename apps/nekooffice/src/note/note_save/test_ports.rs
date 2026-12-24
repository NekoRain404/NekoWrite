//! Test-only history access used by bound-save unit tests.

use std::sync::Arc;

use nekooffice_platform::CancelFlag;
use nekooffice_platform::save_history::{
    HistoryCaptureOutcome, HistoryCaptureRequest, HistoryCleanupOutcome, HistoryConfirmOutcome,
    HistoryConfirmRequest, HistoryDiscardRequest, HistoryListOutcome, HistoryListRequest,
    HistoryProtectOutcome, HistoryProtectRequest, HistoryReadOutcome, HistoryReadRequest,
    HistoryReconcileOutcome, HistoryReconcileRequest, HistoryRootEpoch, HistoryVersionSummary,
    SaveHistoryPort, StagedHistory,
};

use crate::startup_migration::root_session::{HistoryAccess, HistoryGuard};

#[derive(Clone, Default)]
pub(crate) struct TestHistoryAccess;

fn staged(request: &HistoryCaptureRequest) -> StagedHistory {
    StagedHistory {
        document_key: nekooffice_platform::save_history::HistoryDocumentKey::new("test-doc")
            .expect("doc"),
        path_key: nekooffice_platform::save_history::HistoryPathKey::new("test-path")
            .expect("path"),
        binding_id: nekooffice_platform::save_history::HistoryBindingId::new("test-binding")
            .expect("binding"),
        version_id: nekooffice_platform::save_history::HistoryVersionId::new(
            "00000000000000000001-00000000000000000000000000000000",
        )
        .expect("version"),
        sequence: 1,
        old_fingerprint: request.baseline.content().clone(),
        candidate_fingerprint: request.candidate_fingerprint.clone(),
        bytes_len: 0,
        captured_at_ms: request.captured_at_ms,
        target: request.target.clone(),
    }
}

impl SaveHistoryPort for TestHistoryAccess {
    fn capture_old_version(
        &self,
        request: &HistoryCaptureRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCaptureOutcome {
        HistoryCaptureOutcome::Staged(staged(request))
    }

    fn confirm_published(
        &self,
        _request: &HistoryConfirmRequest,
        _cancel: &CancelFlag,
    ) -> HistoryConfirmOutcome {
        HistoryConfirmOutcome::Committed { pruned: 0 }
    }

    fn discard_unpublished(
        &self,
        _request: &HistoryDiscardRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCleanupOutcome {
        HistoryCleanupOutcome::Discarded
    }

    fn protect_unreconciled(
        &self,
        _request: &HistoryProtectRequest,
        _cancel: &CancelFlag,
    ) -> HistoryProtectOutcome {
        HistoryProtectOutcome::Protected
    }

    fn reconcile(
        &self,
        _request: &HistoryReconcileRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReconcileOutcome {
        HistoryReconcileOutcome::Reconciled
    }

    fn list(&self, _request: &HistoryListRequest, _cancel: &CancelFlag) -> HistoryListOutcome {
        HistoryListOutcome::Listed(Vec::<HistoryVersionSummary>::new())
    }

    fn read_version(
        &self,
        _request: &HistoryReadRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReadOutcome {
        HistoryReadOutcome::NotFound
    }
}

impl HistoryGuard for TestHistoryAccess {
    fn port(&self) -> &dyn SaveHistoryPort {
        self
    }

    fn root_epoch(&self) -> HistoryRootEpoch {
        HistoryRootEpoch::new(1).expect("epoch")
    }
}

impl HistoryAccess for TestHistoryAccess {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        Some(Box::new(Self))
    }
}

pub(crate) fn test_history() -> Arc<dyn HistoryAccess> {
    Arc::new(TestHistoryAccess)
}
