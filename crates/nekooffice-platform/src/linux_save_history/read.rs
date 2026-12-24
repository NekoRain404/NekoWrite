//! Bounded version reads used by restore. Every header/payload/fingerprint and
//! root epoch is checked before bytes are allowed to leave the port.

use nekooffice_storage::save_history::{
    HistoryProvenance, HistoryReadOutcome, HistoryReadRequest, HistoryVersionState,
    HistoryVersionSummary,
};
use nekooffice_storage::selected_file::CancelFlag;

use super::store::{self, StoreError};
use crate::linux_verified_root::history_file::HistoryRoot;

fn map(error: StoreError) -> HistoryReadOutcome {
    match error {
        StoreError::StaleRoot => HistoryReadOutcome::StaleRoot,
        StoreError::TooLarge => HistoryReadOutcome::TooLarge,
        StoreError::NoHistory => HistoryReadOutcome::NotFound,
        StoreError::Corrupt => HistoryReadOutcome::IntegrityFailed,
        StoreError::Unavailable | StoreError::Unsafe | StoreError::Cancelled => {
            HistoryReadOutcome::Failed
        }
    }
}

pub(super) fn read_request(
    root: &HistoryRoot,
    request: &HistoryReadRequest,
    cancel: &CancelFlag,
) -> HistoryReadOutcome {
    if cancel.is_cancelled() {
        return HistoryReadOutcome::Failed;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryReadOutcome::StaleRoot;
    }
    let result = (|| -> Result<HistoryReadOutcome, StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(HistoryReadOutcome::NotFound);
        };
        let Some(salt) =
            store::load_salt(root, Some(&v1), false).map_err(|_| StoreError::Unavailable)?
        else {
            return Err(StoreError::Unavailable);
        };
        let path_key = store::path_key(&salt, &request.target);
        let bindings = super::reconcile::load_path_bindings(&v1, &path_key)?;
        let allowed: std::collections::BTreeSet<_> = bindings
            .bindings
            .iter()
            .filter(|binding| binding.document_key == request.document_key)
            .map(|binding| binding.binding_id.clone())
            .collect();
        if bindings
            .bindings
            .iter()
            .any(|binding| binding.path_key != path_key)
        {
            return Err(StoreError::Corrupt);
        }
        let doc_fd = store::doc_dir(&v1.docs, &request.document_key)?;
        let leaf = format!("{}.nhv", request.version_id.as_str());
        for (state_name, state) in [
            ("ordinary", HistoryVersionState::Ordinary),
            ("unreconciled", HistoryVersionState::Unreconciled),
            ("unique", HistoryVersionState::Unique),
        ] {
            let Some(dir) = store::open_state_dir(&doc_fd, state_name)? else {
                continue;
            };
            let found = store::read_record_file(&dir, &leaf)?;
            if let Some((meta, bytes)) = found {
                if meta.document_key != request.document_key
                    || meta.version_id != request.version_id
                    || meta.path_key != path_key
                    || !allowed.contains(&meta.binding_id)
                {
                    return Err(StoreError::Corrupt);
                }
                if meta.bytes_len
                    > nekooffice_storage::save_history::MAX_PRODUCT_HISTORY_CONTENT_BYTES as u64
                {
                    return Ok(HistoryReadOutcome::TooLarge);
                }
                let summary = HistoryVersionSummary {
                    document_key: meta.document_key.clone(),
                    version_id: meta.version_id.clone(),
                    sequence: meta.sequence,
                    captured_at_ms: meta.captured_at_ms,
                    bytes_len: meta.bytes_len,
                    state,
                    old_fingerprint: nekooffice_storage::Fingerprint(meta.old_fp.clone()),
                    candidate_fingerprint: nekooffice_storage::Fingerprint(
                        meta.candidate_fp.clone(),
                    ),
                    provenance: HistoryProvenance::CurrentDocument,
                };
                return Ok(HistoryReadOutcome::Read {
                    summary,
                    bytes,
                    content_fingerprint: nekooffice_storage::Fingerprint(meta.content_fp),
                });
            }
        }
        Ok(HistoryReadOutcome::NotFound)
    })();
    match result {
        Ok(outcome) => outcome,
        Err(error) => map(error),
    }
}
