use super::*;

fn fp(value: &str) -> Fingerprint {
    Fingerprint(value.to_owned())
}

fn summary(sequence: u64, state: HistoryVersionState) -> HistoryVersionSummary {
    HistoryVersionSummary {
        document_key: HistoryDocumentKey::new("doc-a").expect("doc"),
        version_id: HistoryVersionId::new(format!(
            "{sequence:020}-00000000000000000000000000000000"
        ))
        .expect("id"),
        sequence,
        captured_at_ms: sequence,
        bytes_len: 1,
        state,
        old_fingerprint: fp("old"),
        candidate_fingerprint: fp("new"),
        provenance: HistoryProvenance::CurrentDocument,
    }
}

#[test]
fn limits_are_frozen() {
    assert_eq!(MAX_HISTORY_VERSION_BYTES, 20_971_520);
    assert_eq!(MAX_HISTORY_HEADER_BYTES, 4096);
    assert_eq!(MAX_ORDINARY_HISTORY_VERSIONS, 10);
    assert_eq!(MAX_PRODUCT_HISTORY_CONTENT_BYTES, 8_388_608);
}

#[test]
fn version_ids_are_safe_leaves_with_sequence_prefix() {
    let id = HistoryVersionId::for_sequence(42, &[0xab; 16]);
    assert!(id.as_str().starts_with("00000000000000000042-"));
    assert_eq!(version_sequence_from_id(&id), Some(42));
    assert!(HistoryVersionId::new("../escape").is_none());
    assert!(HistoryVersionId::new("a/b").is_none());
    assert!(HistoryDocumentKey::new("..").is_none());
    assert!(HistoryBindingId::new("").is_none());
}

#[test]
fn reconcile_table_uses_content_fingerprints_and_never_guesses() {
    let old = fp("old");
    let new = fp("new");
    assert_eq!(
        classify_reconcile(Some(&new), &old, &new),
        ReconcileDecision::Published
    );
    assert_eq!(
        classify_reconcile(Some(&old), &old, &new),
        ReconcileDecision::NotPublished
    );
    assert_eq!(
        classify_reconcile(None, &old, &new),
        ReconcileDecision::Unresolved
    );
    assert_eq!(
        classify_reconcile(Some(&fp("other")), &old, &new),
        ReconcileDecision::Unresolved
    );
    assert_eq!(
        classify_reconcile(Some(&old), &old, &old),
        ReconcileDecision::Unresolved
    );
}

#[test]
fn prune_keeps_protected_entries_and_only_oldest_ordinary() {
    let mut entries = vec![
        summary(1, HistoryVersionState::Ordinary),
        summary(2, HistoryVersionState::Unreconciled),
        summary(3, HistoryVersionState::Unique),
        summary(4, HistoryVersionState::Ordinary),
        summary(5, HistoryVersionState::Ordinary),
    ];
    let remove = select_ordinary_prune(&entries, 1);
    assert_eq!(
        remove,
        vec![entries[0].version_id.clone(), entries[3].version_id.clone()]
    );
    entries.truncate(2);
    assert!(select_ordinary_prune(&entries, 10).is_empty());
}

#[test]
fn staged_debug_redacts_identity_and_content_lengths_only() {
    let staged = StagedHistory {
        document_key: HistoryDocumentKey::new("secret-doc").expect("doc"),
        path_key: HistoryPathKey::new("secret-path").expect("path"),
        binding_id: HistoryBindingId::new("binding").expect("binding"),
        version_id: HistoryVersionId::new("00000000000000000001-00").expect("version"),
        sequence: 1,
        old_fingerprint: fp("secret-old"),
        candidate_fingerprint: fp("secret-new"),
        bytes_len: 12,
        captured_at_ms: 3,
        target: SelectedFileTarget::new("/tmp/secret.md").expect("target"),
    };
    let debug = format!("{staged:?}");
    assert!(!debug.contains("secret"));
    assert!(debug.contains("bytes_len: 12"));
}
