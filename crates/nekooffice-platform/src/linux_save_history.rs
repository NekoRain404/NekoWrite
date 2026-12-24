//! Linux save-history adapter bound to one authorized VerifiedRoot.

mod codec;
mod read;
mod reconcile;
mod store;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::os::fd::OwnedFd;

use nekooffice_storage::Fingerprint;
use nekooffice_storage::save_history::{
    HistoryBindingId, HistoryCaptureOutcome, HistoryCaptureRequest, HistoryCleanupOutcome,
    HistoryConfirmOutcome, HistoryConfirmRequest, HistoryDiscardRequest, HistoryDocumentKey,
    HistoryListOutcome, HistoryListRequest, HistoryProtectOutcome, HistoryProtectRequest,
    HistoryReadOutcome, HistoryReadRequest, HistoryReconcileOutcome, HistoryReconcileRequest,
    HistoryRootEpoch, HistoryVersionId, SaveHistoryPort, StagedHistory, hex,
};
use nekooffice_storage::selected_file::CancelFlag;
use nekooffice_storage::selected_file_read::{
    SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
};
use sha2::{Digest, Sha256};

use crate::linux_selected_file_read::LinuxSelectedFileReadPort;
use crate::linux_verified_root::history_file::HistoryRoot;
use codec::{BindingMeta, RecordMeta};
use store::StoreError;

pub struct LinuxSaveHistoryPort {
    root: HistoryRoot,
}

/// Content fingerprint shared with the app worker so candidate capture uses
/// the same SHA-256 encoding as stored history records.
pub fn content_fingerprint(bytes: &[u8]) -> Fingerprint {
    codec::content_fingerprint(bytes)
}

impl LinuxSaveHistoryPort {
    pub(crate) fn from_root(root: HistoryRoot) -> Box<dyn SaveHistoryPort> {
        Box::new(Self { root })
    }
}

fn map_capture(error: StoreError) -> HistoryCaptureOutcome {
    match error {
        StoreError::StaleRoot => HistoryCaptureOutcome::StaleRoot,
        StoreError::TooLarge => HistoryCaptureOutcome::TooLarge,
        StoreError::Unsafe => HistoryCaptureOutcome::Unsafe,
        StoreError::Cancelled => HistoryCaptureOutcome::Cancelled,
        StoreError::Corrupt | StoreError::Unavailable | StoreError::NoHistory => {
            HistoryCaptureOutcome::Unavailable
        }
    }
}

fn hash_hex(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_slice());
    out
}

fn derived_nonce(base: &[u8; 16], attempt: u64, retry: u64) -> [u8; 16] {
    let digest = hash_hex(&[base, &attempt.to_le_bytes(), &retry.to_le_bytes()]);
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

fn record_name(id: &HistoryVersionId) -> String {
    format!("{}.nhv", id.as_str())
}

fn state_dirs(
    doc_fd: &OwnedFd,
    create: bool,
) -> Result<Vec<(&'static str, Option<OwnedFd>)>, StoreError> {
    let mut out = Vec::new();
    for state in ["pending", "ordinary", "unreconciled", "unique"] {
        let fd = if create {
            Some(store::ensure_state_dir(doc_fd, state)?)
        } else {
            store::open_state_dir(doc_fd, state)?
        };
        out.push((state, fd));
    }
    Ok(out)
}

fn allocate_version(
    doc_fd: &OwnedFd,
    base_nonce: &[u8; 16],
    attempt: u64,
) -> Result<(u64, HistoryVersionId, [u8; 16]), StoreError> {
    let dirs = state_dirs(doc_fd, true)?;
    let mut max_sequence = 0u64;
    for (_, dir) in &dirs {
        let Some(dir) = dir else { continue };
        for (_, meta) in store::list_records(dir)? {
            max_sequence = max_sequence.max(meta.sequence);
        }
    }
    let mut sequence = max_sequence.checked_add(1).ok_or(StoreError::Unavailable)?;
    for retry in 0..8u64 {
        let nonce = derived_nonce(base_nonce, attempt, retry);
        let id = HistoryVersionId::for_sequence(sequence, &nonce);
        let name = record_name(&id);
        let mut exists = false;
        for (_, dir) in &dirs {
            let Some(dir) = dir else { continue };
            if store::read_record_file(dir, &name)?.is_some() {
                exists = true;
                break;
            }
        }
        if !exists {
            return Ok((sequence, id, nonce));
        }
        sequence = sequence.checked_add(1).ok_or(StoreError::Unavailable)?;
    }
    Err(StoreError::Unavailable)
}

fn accepted_for(
    docs: &OwnedFd,
    doc_key: &HistoryDocumentKey,
) -> Result<BTreeSet<String>, StoreError> {
    let doc_fd = store::doc_dir(docs, doc_key)?;
    let mut accepted = BTreeSet::new();
    for (state, dir) in state_dirs(&doc_fd, false)? {
        let Some(dir) = dir else { continue };
        let _ = state;
        for (_, meta) in store::list_records(&dir)? {
            accepted.insert(meta.old_fp);
            accepted.insert(meta.candidate_fp);
        }
    }
    Ok(accepted)
}

fn matching_binding(
    docs: &OwnedFd,
    bindings: &[BindingMeta],
    baseline: &Fingerprint,
) -> Result<Option<HistoryDocumentKey>, StoreError> {
    for binding in bindings.iter().rev() {
        let mut accepted = accepted_for(docs, &binding.document_key)?;
        accepted.insert(binding.lineage_fp.clone());
        if let Some(next) = &binding.next_fp {
            accepted.insert(next.clone());
        }
        if accepted.contains(&baseline.0) {
            return Ok(Some(binding.document_key.clone()));
        }
    }
    Ok(None)
}

fn read_target(
    request: &HistoryCaptureRequest,
    cancel: &CancelFlag,
) -> Result<SelectedFileReadOutcome, StoreError> {
    let read_request = SelectedFileReadRequest::new(request.target.clone(), request.attempt)
        .map_err(|_| StoreError::Unavailable)?;
    Ok(LinuxSelectedFileReadPort::new().read_existing_file(&read_request, cancel))
}

fn capture_impl(
    root: &HistoryRoot,
    request: &HistoryCaptureRequest,
    cancel: &CancelFlag,
) -> HistoryCaptureOutcome {
    if cancel.is_cancelled() {
        return HistoryCaptureOutcome::Cancelled;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryCaptureOutcome::StaleRoot;
    }
    let read = match read_target(request, cancel) {
        Ok(read) => read,
        Err(error) => return map_capture(error),
    };
    let snapshot = match read {
        SelectedFileReadOutcome::Read(snapshot) => snapshot,
        SelectedFileReadOutcome::Cancelled => return HistoryCaptureOutcome::Cancelled,
        SelectedFileReadOutcome::TooLarge => return HistoryCaptureOutcome::TooLarge,
        SelectedFileReadOutcome::Missing => return HistoryCaptureOutcome::Missing,
        SelectedFileReadOutcome::Unsafe
        | SelectedFileReadOutcome::UnsafePath
        | SelectedFileReadOutcome::ParentMissing
        | SelectedFileReadOutcome::ParentNotDirectory => {
            return HistoryCaptureOutcome::Unsafe;
        }
        SelectedFileReadOutcome::Changed => return HistoryCaptureOutcome::Changed,
        SelectedFileReadOutcome::PermissionDenied
        | SelectedFileReadOutcome::Unsupported
        | SelectedFileReadOutcome::Unavailable
        | SelectedFileReadOutcome::Failed => return HistoryCaptureOutcome::Unavailable,
    };
    if snapshot.baseline() != &request.baseline {
        return HistoryCaptureOutcome::Changed;
    }
    if snapshot.bytes().is_empty() {
        return HistoryCaptureOutcome::Empty;
    }
    let old_fingerprint = snapshot.baseline().content().clone();
    let candidate_fingerprint = request.candidate_fingerprint.clone();
    let payload = snapshot.bytes().to_vec();
    let result = (|| -> Result<StagedHistory, StoreError> {
        let existing = store::open_history(root, false)?;
        let v1 = match existing {
            Some(v1) => {
                let salt = store::load_salt(root, Some(&v1), true)?;
                if salt.is_none() {
                    return Err(StoreError::Corrupt);
                }
                v1
            }
            None => {
                let Some(v1) = store::open_history(root, true)? else {
                    return Err(StoreError::Unavailable);
                };
                let salt = store::load_salt(root, Some(&v1), true)?;
                if salt.is_none() {
                    return Err(StoreError::Unavailable);
                }
                v1
            }
        };
        let salt = store::load_salt(root, Some(&v1), false)?;
        let salt = salt.ok_or(StoreError::Corrupt)?;
        let path_key = store::path_key(&salt, &request.target);
        let bindings = reconcile::load_path_bindings(&v1, &path_key)?;
        let mut docs = BTreeSet::new();
        for binding in &bindings.bindings {
            docs.insert(binding.document_key.as_str().to_owned());
        }
        reconcile::reconcile_docs(&v1.docs, &docs, Some(&old_fingerprint))?;
        // Re-read after reconcile so a just-promoted record can participate in
        // lineage matching.
        let bindings = reconcile::load_path_bindings(&v1, &path_key)?;
        let matched = matching_binding(&v1.docs, &bindings.bindings, &old_fingerprint)?;
        let document_key = match matched {
            Some(key) => key,
            None => {
                let digest = hash_hex(&[
                    &request.nonce,
                    &request.attempt.to_le_bytes(),
                    old_fingerprint.0.as_bytes(),
                ]);
                HistoryDocumentKey::new(hex(&digest)).ok_or(StoreError::Corrupt)?
            }
        };
        let doc_fd = store::ensure_doc_dir(&v1.docs, &document_key)?;
        let _ = state_dirs(&doc_fd, true)?;
        let (sequence, version_id, nonce) =
            allocate_version(&doc_fd, &request.nonce, request.attempt)?;
        let binding_id = HistoryBindingId::new(format!(
            "{}-b{}-{}",
            version_id.as_str(),
            request.attempt,
            hex(&nonce[..4])
        ))
        .ok_or(StoreError::Corrupt)?;
        let path_dir =
            store::binding_dir(&v1.paths, &path_key, true)?.ok_or(StoreError::Unavailable)?;
        let binding = BindingMeta {
            binding_id: binding_id.clone(),
            document_key: document_key.clone(),
            path_key: path_key.clone(),
            lineage_fp: old_fingerprint.0.clone(),
            next_fp: Some(candidate_fingerprint.0.clone()),
            created_at_ms: request.captured_at_ms,
        };
        store::write_binding(&path_dir, &binding)?;
        let content_fp = codec::content_fingerprint(&payload);
        let meta = RecordMeta {
            document_key: document_key.clone(),
            version_id: version_id.clone(),
            path_key: path_key.clone(),
            binding_id: binding_id.clone(),
            sequence,
            captured_at_ms: request.captured_at_ms,
            old_fp: old_fingerprint.0.clone(),
            candidate_fp: candidate_fingerprint.0.clone(),
            bytes_len: payload.len() as u64,
            content_fp: content_fp.0,
            attempt: request.attempt,
        };
        let pending = store::ensure_state_dir(&doc_fd, "pending")?;
        store::write_record_file(&pending, &record_name(&version_id), &meta, &payload)?;
        Ok(StagedHistory {
            document_key,
            path_key,
            binding_id,
            version_id,
            sequence,
            old_fingerprint,
            candidate_fingerprint,
            bytes_len: payload.len() as u64,
            captured_at_ms: request.captured_at_ms,
            target: request.target.clone(),
        })
    })();
    match result {
        Ok(staged) => HistoryCaptureOutcome::Staged(staged),
        Err(error) => map_capture(error),
    }
}

fn confirm_impl(
    root: &HistoryRoot,
    request: &HistoryConfirmRequest,
    cancel: &CancelFlag,
) -> HistoryConfirmOutcome {
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryConfirmOutcome::StaleRoot;
    }
    let result = (|| -> Result<HistoryConfirmOutcome, StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(HistoryConfirmOutcome::PendingReconcile);
        };
        let salt = match store::load_salt(root, Some(&v1), false) {
            Ok(Some(salt)) => salt,
            Ok(None) => return Err(StoreError::Corrupt),
            Err(error) => return Err(error),
        };
        if store::path_key(&salt, &request.staged.target) != request.staged.path_key {
            return Err(StoreError::Corrupt);
        }
        let doc_fd = store::doc_dir(&v1.docs, &request.staged.document_key)?;
        match reconcile::move_pending_to_ordinary(&doc_fd, &request.staged) {
            Ok(()) => {}
            Err(StoreError::NoHistory) => return Ok(HistoryConfirmOutcome::PendingReconcile),
            Err(StoreError::Corrupt) => return Ok(HistoryConfirmOutcome::PendingReconcile),
            Err(error) => return Err(error),
        }
        // Update lineage via a fresh create-only binding; failures here do not
        // invalidate the committed version because reconciliation scans records.
        if let Ok(Some(path_dir)) = store::binding_dir(&v1.paths, &request.staged.path_key, true) {
            let binding_id = HistoryBindingId::new(format!(
                "{}-c{}",
                request.staged.version_id.as_str(),
                request.staged.sequence
            ));
            if let Some(binding_id) = binding_id {
                let binding = BindingMeta {
                    binding_id,
                    document_key: request.staged.document_key.clone(),
                    path_key: request.staged.path_key.clone(),
                    lineage_fp: request.staged.candidate_fingerprint.0.clone(),
                    next_fp: None,
                    created_at_ms: request.staged.captured_at_ms,
                };
                let _ = store::write_binding(&path_dir, &binding);
            }
        }
        if cancel.is_cancelled() {
            return Ok(HistoryConfirmOutcome::CommittedPruneDeferred);
        }
        match reconcile::prune_ordinary(&doc_fd) {
            Ok(pruned) => Ok(HistoryConfirmOutcome::Committed { pruned }),
            Err(_) => Ok(HistoryConfirmOutcome::CommittedPruneDeferred),
        }
    })();
    match result {
        Ok(outcome) => outcome,
        Err(StoreError::StaleRoot) => HistoryConfirmOutcome::StaleRoot,
        Err(_) => HistoryConfirmOutcome::Failed,
    }
}

fn discard_impl(
    root: &HistoryRoot,
    request: &HistoryDiscardRequest,
    cancel: &CancelFlag,
) -> HistoryCleanupOutcome {
    if cancel.is_cancelled() {
        return HistoryCleanupOutcome::Failed;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryCleanupOutcome::StaleRoot;
    }
    let result = (|| -> Result<HistoryCleanupOutcome, StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(HistoryCleanupOutcome::NotFound);
        };
        let doc_fd = store::doc_dir(&v1.docs, &request.staged.document_key)?;
        let Some(pending) = store::open_state_dir(&doc_fd, "pending")? else {
            return Ok(HistoryCleanupOutcome::NotFound);
        };
        match store::delete_record(&pending, &record_name(&request.staged.version_id)) {
            Ok(()) => Ok(HistoryCleanupOutcome::Discarded),
            Err(StoreError::NoHistory) => Ok(HistoryCleanupOutcome::NotFound),
            Err(error) => Err(error),
        }
    })();
    match result {
        Ok(outcome) => outcome,
        Err(StoreError::StaleRoot) => HistoryCleanupOutcome::StaleRoot,
        Err(_) => HistoryCleanupOutcome::Failed,
    }
}

fn protect_impl(
    root: &HistoryRoot,
    request: &HistoryProtectRequest,
    cancel: &CancelFlag,
) -> HistoryProtectOutcome {
    if cancel.is_cancelled() {
        return HistoryProtectOutcome::Failed;
    }
    if root.check_epoch(request.root_epoch).is_err() {
        return HistoryProtectOutcome::StaleRoot;
    }
    let result = (|| -> Result<HistoryProtectOutcome, StoreError> {
        let Some(v1) = store::open_history(root, false)? else {
            return Ok(HistoryProtectOutcome::NotFound);
        };
        let doc_fd = store::doc_dir(&v1.docs, &request.document_key)?;
        let Some(pending) = store::open_state_dir(&doc_fd, "pending")? else {
            return Ok(HistoryProtectOutcome::NotFound);
        };
        let unreconciled = store::ensure_state_dir(&doc_fd, "unreconciled")?;
        let name = record_name(&request.version_id);
        match store::move_record(&pending, &name, &unreconciled, &name) {
            Ok(()) => Ok(HistoryProtectOutcome::Protected),
            Err(StoreError::NoHistory) => Ok(HistoryProtectOutcome::NotFound),
            Err(error) => Err(error),
        }
    })();
    match result {
        Ok(outcome) => outcome,
        Err(StoreError::StaleRoot) => HistoryProtectOutcome::StaleRoot,
        Err(_) => HistoryProtectOutcome::Failed,
    }
}

impl SaveHistoryPort for LinuxSaveHistoryPort {
    fn capture_old_version(
        &self,
        request: &HistoryCaptureRequest,
        cancel: &CancelFlag,
    ) -> HistoryCaptureOutcome {
        capture_impl(&self.root, request, cancel)
    }

    fn confirm_published(
        &self,
        request: &HistoryConfirmRequest,
        cancel: &CancelFlag,
    ) -> HistoryConfirmOutcome {
        confirm_impl(&self.root, request, cancel)
    }

    fn discard_unpublished(
        &self,
        request: &HistoryDiscardRequest,
        cancel: &CancelFlag,
    ) -> HistoryCleanupOutcome {
        discard_impl(&self.root, request, cancel)
    }

    fn protect_unreconciled(
        &self,
        request: &HistoryProtectRequest,
        cancel: &CancelFlag,
    ) -> HistoryProtectOutcome {
        protect_impl(&self.root, request, cancel)
    }

    fn reconcile(
        &self,
        request: &HistoryReconcileRequest,
        cancel: &CancelFlag,
    ) -> HistoryReconcileOutcome {
        reconcile::reconcile_request(&self.root, request, cancel)
    }

    fn list(&self, request: &HistoryListRequest, cancel: &CancelFlag) -> HistoryListOutcome {
        reconcile::list_request(&self.root, request, cancel)
    }

    fn read_version(
        &self,
        request: &HistoryReadRequest,
        cancel: &CancelFlag,
    ) -> HistoryReadOutcome {
        read::read_request(&self.root, request, cancel)
    }
}

#[allow(dead_code)]
fn _unused(_: HistoryRootEpoch, _: ()) {}
