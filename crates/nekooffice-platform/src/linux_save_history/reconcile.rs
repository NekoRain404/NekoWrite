//! Deterministic pending reconciliation and listing over a root-bound store.

use std::collections::BTreeSet;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_storage::Fingerprint;
use nekooffice_storage::save_history::{
    HistoryListOutcome, HistoryListRequest, HistoryProvenance, HistoryReconcileOutcome,
    HistoryReconcileRequest, HistoryVersionState, HistoryVersionSummary, ReconcileDecision,
    StagedHistory, classify_reconcile, select_ordinary_prune,
};
use nekooffice_storage::selected_file::{CancelFlag, SelectedFileTarget};
use nekooffice_storage::selected_file_read::{
    SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
};

use super::codec::{BindingMeta, RecordMeta};
use super::store::{self, StoreError, V1Dirs};
use crate::linux_selected_file_read::LinuxSelectedFileReadPort;
use crate::linux_verified_root::history_file::HistoryRoot;

pub(super) struct PathBindings {
    pub(super) bindings: Vec<BindingMeta>,
}
use std::os::fd::OwnedFd;

fn map_root(error: StoreError) -> HistoryReconcileOutcome {
    match error {
        StoreError::StaleRoot => HistoryReconcileOutcome::StaleRoot,
        StoreError::Unavailable | StoreError::NoHistory | StoreError::TooLarge => {
            HistoryReconcileOutcome::Unavailable
        }
        StoreError::Corrupt | StoreError::Unsafe | StoreError::Cancelled => {
            HistoryReconcileOutcome::Failed
        }
    }
}

fn map_list(error: StoreError) -> HistoryListOutcome {
    match error {
        StoreError::StaleRoot => HistoryListOutcome::StaleRoot,
        StoreError::Unavailable | StoreError::TooLarge => HistoryListOutcome::Unavailable,
        StoreError::Corrupt
        | StoreError::Unsafe
        | StoreError::NoHistory
        | StoreError::Cancelled => HistoryListOutcome::Failed,
    }
}

pub(super) fn load_path_bindings(
    v1: &V1Dirs,
    path_key: &nekooffice_storage::save_history::HistoryPathKey,
) -> Result<PathBindings, StoreError> {
    let Some(dir) = store::binding_dir(&v1.paths, path_key, false)? else {
        return Ok(PathBindings {
            bindings: Vec::new(),
        });
    };
    let bindings = store::read_bindings(&dir)?;
    let _ = dir;
    Ok(PathBindings { bindings })
}

pub(super) fn read_current_fingerprint(
    target: &SelectedFileTarget,
    cancel: &CancelFlag,
) -> Option<Fingerprint> {
    if cancel.is_cancelled() {
        return None;
    }
    let request = SelectedFileReadRequest::new(target.clone(), 1).ok()?;
    match LinuxSelectedFileReadPort::new().read_existing_file(&request, cancel) {
        SelectedFileReadOutcome::Read(snapshot) => Some(snapshot.baseline().content().clone()),
        _ => None,
    }
}

pub(super) fn reconcile_docs(
    docs: &OwnedFd,
    binding_docs: &BTreeSet<String>,
    current: Option<&Fingerprint>,
) -> Result<(), StoreError> {
    for document_key in binding_docs {
        let doc_key = match nekooffice_storage::save_history::HistoryDocumentKey::new(document_key)
        {
            Some(key) => key,
            None => return Err(StoreError::Corrupt),
        };
        let Ok(doc_fd) = store::doc_dir(docs, &doc_key) else {
            continue;
        };
        let Some(pending) = store::open_state_dir(&doc_fd, "pending")? else {
            continue;
        };
        let pending_records = store::list_records(&pending)?;
        if pending_records.is_empty() {
            continue;
        }
        let ordinary = store::ensure_state_dir(&doc_fd, "ordinary")?;
        let unreconciled = store::ensure_state_dir(&doc_fd, "unreconciled")?;
        for (name, meta) in pending_records {
            let old = Fingerprint(meta.old_fp.clone());
            let candidate = Fingerprint(meta.candidate_fp.clone());
            match classify_reconcile(current, &old, &candidate) {
                ReconcileDecision::Published => {
                    match store::move_record(&pending, &name, &ordinary, &name) {
                        Ok(()) => {}
                        Err(StoreError::Corrupt) => {
                            // A duplicate ordinary id is ambiguous; protect it.
                            store::move_record(&pending, &name, &unreconciled, &name)?;
                        }
                        Err(error) => return Err(error),
                    }
                }
                ReconcileDecision::NotPublished => {
                    if store::delete_record(&pending, &name).is_err() {
                        return Err(StoreError::Unavailable);
                    }
                }
                ReconcileDecision::Unresolved => {
                    store::move_record(&pending, &name, &unreconciled, &name)?;
                }
            }
        }
    }
    Ok(())
}

fn accepted_fingerprints_for_doc(
    docs: &OwnedFd,
    binding: &BindingMeta,
) -> Result<BTreeSet<String>, StoreError> {
    let mut accepted = BTreeSet::new();
    accepted.insert(binding.lineage_fp.clone());
    if let Some(next) = &binding.next_fp {
        accepted.insert(next.clone());
    }
    let Some(doc_key) =
        nekooffice_storage::save_history::HistoryDocumentKey::new(binding.document_key.as_str())
    else {
        return Err(StoreError::Corrupt);
    };
    let Ok(doc_fd) = store::doc_dir(docs, &doc_key) else {
        return Ok(accepted);
    };
    for state in ["pending", "ordinary", "unreconciled", "unique"] {
        let Some(dir) = store::open_state_dir(&doc_fd, state)? else {
            continue;
        };
        for (_, meta) in store::list_records(&dir)? {
            accepted.insert(meta.old_fp);
            accepted.insert(meta.candidate_fp);
        }
    }
    Ok(accepted)
}

pub(super) fn reconcile_request(
    root: &HistoryRoot,
    request: &HistoryReconcileRequest,
    cancel: &CancelFlag,
) -> HistoryReconcileOutcome {
    if cancel.is_cancelled() {
        return HistoryReconcileOutcome::Failed;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryReconcileOutcome::StaleRoot;
    }
    let result = (|| -> Result<(), StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(());
        };
        let Some(salt) =
            store::load_salt(root, Some(&v1), false).map_err(|_| StoreError::Unavailable)?
        else {
            return Err(StoreError::Unavailable);
        };
        let path_key = store::path_key(&salt, &request.target);
        let bindings = load_path_bindings(&v1, &path_key)?;
        let mut docs = BTreeSet::new();
        for binding in &bindings.bindings {
            docs.insert(binding.document_key.as_str().to_owned());
        }
        if docs.is_empty() {
            return Ok(());
        }
        let live = read_current_fingerprint(&request.target, cancel);
        reconcile_docs(&v1.docs, &docs, live.as_ref())?;
        Ok(())
    })();
    match result {
        Ok(()) => HistoryReconcileOutcome::Reconciled,
        Err(error) => map_root(error),
    }
}

fn summary(
    meta: &RecordMeta,
    state: HistoryVersionState,
    provenance: HistoryProvenance,
) -> HistoryVersionSummary {
    HistoryVersionSummary {
        document_key: meta.document_key.clone(),
        version_id: meta.version_id.clone(),
        sequence: meta.sequence,
        captured_at_ms: meta.captured_at_ms,
        bytes_len: meta.bytes_len,
        state,
        old_fingerprint: Fingerprint(meta.old_fp.clone()),
        candidate_fingerprint: Fingerprint(meta.candidate_fp.clone()),
        provenance,
    }
}

pub(super) fn list_request(
    root: &HistoryRoot,
    request: &HistoryListRequest,
    cancel: &CancelFlag,
) -> HistoryListOutcome {
    if cancel.is_cancelled() {
        return HistoryListOutcome::Failed;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryListOutcome::StaleRoot;
    }
    let result = (|| -> Result<Vec<HistoryVersionSummary>, StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(Vec::new());
        };
        let Some(salt) =
            store::load_salt(root, Some(&v1), false).map_err(|_| StoreError::Unavailable)?
        else {
            return Err(StoreError::Unavailable);
        };
        let path_key = store::path_key(&salt, &request.target);
        let bindings = load_path_bindings(&v1, &path_key)?;
        if bindings.bindings.is_empty() {
            return Ok(Vec::new());
        }
        for binding in &bindings.bindings {
            if binding.path_key != path_key {
                return Err(StoreError::Corrupt);
            }
        }
        let current = request.baseline.content();
        let mut out = Vec::new();
        let mut docs: std::collections::BTreeMap<String, Vec<&BindingMeta>> =
            std::collections::BTreeMap::new();
        for binding in &bindings.bindings {
            docs.entry(binding.document_key.as_str().to_owned())
                .or_default()
                .push(binding);
        }
        for (doc_name, doc_bindings) in docs {
            let Some(document_key) =
                nekooffice_storage::save_history::HistoryDocumentKey::new(&doc_name)
            else {
                return Err(StoreError::Corrupt);
            };
            let mut accepted = BTreeSet::new();
            let mut allowed_binding_ids = BTreeSet::new();
            for binding in &doc_bindings {
                accepted.extend(accepted_fingerprints_for_doc(&v1.docs, binding)?);
                allowed_binding_ids.insert(binding.binding_id.clone());
            }
            let provenance = if accepted.contains(&current.0) {
                HistoryProvenance::CurrentDocument
            } else {
                HistoryProvenance::EarlierPathNeedConfirm
            };
            let doc_fd = store::doc_dir(&v1.docs, &document_key)?;
            for (state_name, state) in [
                ("ordinary", HistoryVersionState::Ordinary),
                ("unreconciled", HistoryVersionState::Unreconciled),
                ("unique", HistoryVersionState::Unique),
            ] {
                let Some(dir) = store::open_state_dir(&doc_fd, state_name)? else {
                    continue;
                };
                for (_, meta) in store::list_records(&dir)? {
                    if meta.document_key != document_key
                        || meta.path_key != path_key
                        || !allowed_binding_ids.contains(&meta.binding_id)
                    {
                        return Err(StoreError::Corrupt);
                    }
                    out.push(summary(&meta, state, provenance));
                }
            }
        }
        out.sort_by_key(|entry| {
            (
                entry.document_key.as_str().to_owned(),
                entry.sequence,
                entry.version_id.as_str().to_owned(),
            )
        });
        Ok(out)
    })();
    match result {
        Ok(entries) => HistoryListOutcome::Listed(entries),
        Err(error) => map_list(error),
    }
}

#[cfg(test)]
pub(super) static FAIL_PRUNE: AtomicBool = AtomicBool::new(false);

pub(super) fn prune_ordinary(doc_fd: &OwnedFd) -> Result<u64, StoreError> {
    #[cfg(test)]
    if FAIL_PRUNE.load(Ordering::SeqCst) {
        return Err(StoreError::Unavailable);
    }
    let ordinary = store::ensure_state_dir(doc_fd, "ordinary")?;
    let records = store::list_records(&ordinary)?;
    let entries: Vec<HistoryVersionSummary> = records
        .iter()
        .map(|(_, meta)| {
            summary(
                meta,
                HistoryVersionState::Ordinary,
                HistoryProvenance::CurrentDocument,
            )
        })
        .collect();
    let remove = select_ordinary_prune(
        &entries,
        nekooffice_storage::save_history::MAX_ORDINARY_HISTORY_VERSIONS,
    );
    let mut pruned = 0;
    for id in remove {
        store::delete_record(&ordinary, &format!("{}.nhv", id.as_str()))?;
        pruned += 1;
    }
    Ok(pruned)
}

pub(super) fn move_pending_to_ordinary(
    doc_fd: &OwnedFd,
    staged: &StagedHistory,
) -> Result<(), StoreError> {
    let pending = store::ensure_state_dir(doc_fd, "pending")?;
    let ordinary = store::ensure_state_dir(doc_fd, "ordinary")?;
    let name = format!("{}.nhv", staged.version_id.as_str());
    store::move_record(&pending, &name, &ordinary, &name)
}
