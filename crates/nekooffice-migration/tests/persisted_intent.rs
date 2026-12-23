//! NKO-118 one-slot intent persistence: receipts prove a complete create-only
//! commit, not a migrated or verified data root. All effects are injected.

#[path = "persisted_intent/codec.rs"]
mod codec;
#[path = "persisted_intent/failure.rs"]
mod failure;
#[path = "persisted_intent/fixture.rs"]
mod fixture;

use fixture::{ScriptedPort, binding, fingerprint, id};
use nekooffice_migration::persisted_intent::{
    IntentBinding, IntentPersistenceResult, persist_intent,
};

#[test]
fn only_a_complete_confirmed_commit_returns_the_bound_receipt() {
    let binding = binding();
    let attempt_id = id("persisted-1");
    let mut port = ScriptedPort::success();
    let result = persist_intent(binding.clone(), attempt_id.clone(), &mut port, || false);
    let IntentPersistenceResult::Persisted(receipt) = result else {
        panic!("complete commit must return a receipt: {result:?}");
    };
    assert_eq!(receipt.binding(), &binding);
    assert_eq!(receipt.attempt_id(), &attempt_id);
    assert_eq!(receipt.fingerprint(), &fingerprint());
    assert_eq!(
        port.call_names(),
        ["stage", "inspect", "publish", "sync", "read_back"]
    );
    assert!(port.calls.iter().all(|(seen, _)| seen == &attempt_id));
    assert_eq!(port.candidates.len(), 1);
    assert_eq!(IntentBinding::decode(&port.candidates[0].0), Ok(binding));
}

#[test]
fn every_binding_field_changes_the_bytes_submitted_to_the_port() {
    let base = binding();
    let mut candidates = Vec::new();
    for field in 0..5 {
        let mut values = [
            base.source(),
            base.target(),
            base.version(),
            base.confirmation(),
        ];
        if field < 4 {
            values[field] = b"different\xFF\0opaque";
        }
        let next =
            IntentBinding::new(values[0], values[1], values[2], values[3]).expect("valid bytes");
        let mut port = ScriptedPort::success();
        let result = persist_intent(
            next.clone(),
            id(&format!("field-{field}")),
            &mut port,
            || false,
        );
        assert!(matches!(result, IntentPersistenceResult::Persisted(_)));
        assert_eq!(IntentBinding::decode(&port.candidates[0].0), Ok(next));
        candidates.push(port.candidates.pop().expect("one candidate").0);
    }
    for (index, candidate) in candidates.iter().enumerate() {
        for other in &candidates[index + 1..] {
            assert_ne!(candidate, other);
        }
    }
}

#[test]
fn a_second_same_slot_attempt_never_replaces_even_identical_record_bytes() {
    use fixture::SlotPort;
    use std::sync::{Arc, Mutex};
    let slot = Arc::new(Mutex::new(None));
    let first = binding();
    let result = persist_intent(
        first.clone(),
        id("first"),
        &mut SlotPort::new(slot.clone()),
        || false,
    );
    assert!(matches!(result, IntentPersistenceResult::Persisted(_)));
    let recorded = slot.lock().expect("slot lock").clone().expect("record");
    for (index, candidate) in [
        first,
        IntentBinding::new(b"changed", b"t", b"v", b"c").expect("valid"),
    ]
    .into_iter()
    .enumerate()
    {
        let result = persist_intent(
            candidate,
            id(&format!("second-{index}")),
            &mut SlotPort::new(slot.clone()),
            || false,
        );
        assert!(matches!(
            result,
            IntentPersistenceResult::ExternalReconciliationRequired { .. }
        ));
        assert_eq!(slot.lock().expect("slot lock").as_ref(), Some(&recorded));
    }
}

#[test]
fn concurrent_same_slot_creates_return_one_receipt_and_one_external_reconciliation() {
    use fixture::SlotPort;
    use std::sync::{Arc, Barrier, Mutex};
    let slot = Arc::new(Mutex::new(None));
    let barrier = Arc::new(Barrier::new(2));
    let mut threads = Vec::new();
    for index in 0..2 {
        let mut port = SlotPort::new(slot.clone());
        port.inspect_barrier = Some(barrier.clone());
        threads.push(std::thread::spawn(move || {
            let binding =
                IntentBinding::new(format!("source-{index}"), b"t", b"v", b"c").expect("valid");
            persist_intent(binding, id(&format!("racing-{index}")), &mut port, || false)
        }));
    }
    let results: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().expect("no panic"))
        .collect();
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result, IntentPersistenceResult::Persisted(_)))
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(
                result,
                IntentPersistenceResult::ExternalReconciliationRequired { .. }
            ))
            .count(),
        1
    );
    let record = slot.lock().expect("slot lock").clone().expect("record");
    let IntentPersistenceResult::Persisted(receipt) = results
        .into_iter()
        .find(|result| matches!(result, IntentPersistenceResult::Persisted(_)))
        .expect("one receipt")
    else {
        unreachable!()
    };
    assert_eq!(
        IntentBinding::decode(&record).as_ref(),
        Ok(receipt.binding())
    );
}
