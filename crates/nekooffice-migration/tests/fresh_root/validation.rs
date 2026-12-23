use super::fixture::{
    TEST_BASE, TEST_TEXT_VERSION, binding, binding_for, created_observation, directory_observation,
    entries_record_only, observation as obs, observation_binding, observation_binding_for,
    observation_for_raw, record_bytes, record_bytes_for, record_observation, valid_observation,
};
use nekooffice_migration::fresh_root::{
    FreshRootBinding, FreshRootCreateOutcome as Create, FreshRootDirectoryObservation as Dir,
    FreshRootEntries as Entries, FreshRootEntry as Entry, FreshRootGuardState as Guard,
    FreshRootObservation as Obs, FreshRootObservationBinding, FreshRootObserveOutcome as Observe,
    FreshRootReceipt, FreshRootRecordFile as File, FreshRootRecordObservation as Rec,
    FreshRootRefusal as R, FreshRootRequest as Req, FreshRootValidationError as E, RootRecord,
    RootRecordError as RE, validate_created_outcome, validate_observed_outcome,
};
use std::os::unix::ffi::OsStrExt;
fn receipt(b: &FreshRootBinding, r: &Req, o: &Obs) -> Result<FreshRootReceipt, E> {
    validate_created_outcome(b, r, &Create::CreatedConfirmed(o.clone()))
}
fn bad(b: &FreshRootBinding, r: &Req, o: &Obs) -> E {
    receipt(b, r, o).expect_err("rejected")
}
fn bad_observed(b: &FreshRootObservationBinding, r: &Req, o: &Obs) -> E {
    let outcome = Observe::Observed(o.clone());
    validate_observed_outcome(b, r, &outcome).expect_err("rejected")
}
#[test]
fn created_confirmed_requires_all_gates_and_returns_bound_receipt() {
    let b = binding();
    let r = b.request().clone();
    let o = created_observation(&b);
    let out = receipt(&b, &r, &o).expect("receipt");
    assert_eq!(out.binding(), &b);
    assert_eq!(out.directory(), directory_observation());
    assert_eq!((out.generation(), out.epoch()), (1, 1));
    let reasons = [
        R::BaseMissing,
        R::BaseNotDirectory,
        R::BasePermissionDenied,
        R::BaseUnavailable,
        R::UnsafeBase,
        R::Unsupported,
        R::GuardPresent,
        R::Cancelled,
    ];
    let refusals = reasons.into_iter().map(Create::RefusedNoChange);
    let other = [
        Create::AlreadyPresent,
        Create::MayHaveChanged,
        Create::Indeterminate,
    ];
    for outcome in refusals.chain(other) {
        let res = validate_created_outcome(&b, &r, &outcome);
        assert_eq!(res, Err(E::NotCreatedConfirmed));
    }
}
#[test]
fn observed_only_produces_a_snapshot_and_cannot_upgrade_to_receipt() {
    let ob = observation_binding();
    let r = ob.request().clone();
    let o = observation_for_raw(ob.target_raw().as_bytes(), false, false);
    let outcome = Observe::Observed(o.clone());
    let snap = validate_observed_outcome(&ob, &r, &outcome).expect("snapshot");
    assert_eq!(snap.binding(), &ob);
    assert_eq!(snap.directory(), directory_observation());
    let b = binding();
    assert_eq!(bad(&b, b.request(), &o), E::BaseSyncNotConfirmed);
    let no_commit = observation_for_raw(ob.target_raw().as_bytes(), true, false);
    assert_eq!(bad(&b, b.request(), &no_commit), E::CommitNotConfirmed);
    let claimed = observation_for_raw(ob.target_raw().as_bytes(), true, true);
    let outcome = Observe::Observed(claimed);
    let snap = validate_observed_outcome(&ob, &r, &outcome).expect("snapshot");
    assert_eq!(snap.binding(), &ob);
    let res = validate_observed_outcome(&ob, &r, &Observe::Indeterminate);
    assert_eq!(res, Err(E::NotObserved));
}
#[test]
fn entries_guard_and_record_structure_failures_are_rejected() {
    let b = binding();
    let r = b.request().clone();
    let ob = observation_binding();
    let dir = directory_observation();
    let absent = [Guard::Absent; 2];
    let record = || record_observation(&b);
    let entries = |e| obs(e, record(), absent, dir, true, true);
    let guards = |g| obs(entries_record_only(), record(), g, dir, true, true);
    let rec = |x| obs(entries_record_only(), x, absent, dir, true, true);
    let present =
        |regular, bytes: Vec<u8>| rec(Rec::Present(File::new(regular, bytes).expect("bounded")));
    let bytes = record_bytes(&b);
    let mut corrupt = bytes.clone();
    corrupt[0] = b'X';
    let mut trailing = bytes.clone();
    trailing.push(0);
    let mut oversized = bytes.clone();
    oversized.resize(4113, 0);
    let other = RootRecord::fresh_empty("/fixture-root/other/nekooffice")
        .expect("other")
        .encode();
    let cases = [
        (entries(Entries::Empty), E::EntriesNotRecordOnly),
        (
            entries(Entries::One(Entry::new("extra").expect("extra"))),
            E::EntriesNotRecordOnly,
        ),
        (entries(Entries::MoreThanOne), E::EntriesNotRecordOnly),
        (guards([Guard::Present, Guard::Absent]), E::GuardPresent),
        (guards([Guard::Absent, Guard::Present]), E::GuardPresent),
        (rec(Rec::Absent), E::RecordAbsent),
        (present(false, bytes.clone()), E::RecordNotRegular),
        (present(true, other), E::RecordTargetMismatch),
        (present(true, corrupt), E::RecordInvalid(RE::InvalidMagic)),
        (
            present(true, bytes[..16].to_vec()),
            E::RecordInvalid(RE::Truncated),
        ),
        (present(true, trailing), E::RecordInvalid(RE::TrailingBytes)),
        (
            present(true, oversized),
            E::RecordInvalid(RE::RecordTooLong),
        ),
        (present(true, Vec::new()), E::RecordInvalid(RE::Truncated)),
    ];
    for (index, (o, expected)) in cases.into_iter().enumerate() {
        assert_eq!(bad(&b, &r, &o), expected, "case {index}");
    }
    let present_guard = guards([Guard::Present, Guard::Absent]);
    assert_eq!(bad_observed(&ob, &r, &present_guard), E::GuardPresent);
}
#[test]
fn directory_identity_permission_fsync_and_commit_flags_are_gated() {
    let b = binding();
    let r = b.request().clone();
    let ob = observation_binding();
    let record = record_observation(&b);
    let dir = |mode, is_dir, owner, path| Dir::new(17, 23, 1000, mode, is_dir, owner, path);
    let with_dir = |d| {
        obs(
            entries_record_only(),
            record.clone(),
            [Guard::Absent; 2],
            d,
            true,
            true,
        )
    };
    let cases = [
        (dir(0o040700, false, true, true), E::DirectoryNotDirectory),
        (dir(0o040700, true, false, true), E::DirectoryOwnerMismatch),
        (
            dir(0o040700, true, true, false),
            E::DirectoryIdentityMismatch,
        ),
        (dir(0o040755, true, true, true), E::DirectoryPermissions),
        (dir(0o040701, true, true, true), E::DirectoryPermissions),
        (dir(0o040707, true, true, true), E::DirectoryPermissions),
    ];
    for (d, expected) in cases {
        let o = with_dir(d);
        assert_eq!(bad(&b, &r, &o), expected);
        assert_eq!(bad_observed(&ob, &r, &o), expected);
    }
    assert_eq!(
        bad(&b, &r, &valid_observation(&b, false, true)),
        E::BaseSyncNotConfirmed
    );
    assert_eq!(
        bad(&b, &r, &valid_observation(&b, true, false)),
        E::CommitNotConfirmed
    );
    let wrong = Req::new(
        "/fixture-root/other",
        "nekooffice",
        "dev.nekowite.app",
        "nekooffice.migration",
        record_bytes_for(b"/fixture-root/other/nekooffice"),
    )
    .expect("valid");
    let good = created_observation(&b);
    assert_eq!(bad(&b, &wrong, &good), E::RequestMismatch);
    assert_eq!(bad_observed(&ob, &wrong, &good), E::RequestMismatch);
}
#[test]
fn record_bytes_mismatch_is_rejected_without_skipping_structure() {
    let b = binding();
    let good = created_observation(&b);
    let tampered = Req::new(
        TEST_BASE,
        "nekooffice",
        "dev.nekowite.app",
        "nekooffice.migration",
        b"wrong-record".to_vec(),
    )
    .expect("valid request");
    assert_eq!(bad(&b, &tampered, &good), E::RecordBytesMismatch);
    let ob = observation_binding();
    let observed = observation_for_raw(ob.target_raw().as_bytes(), false, false);
    assert_eq!(
        bad_observed(&ob, &tampered, &observed),
        E::RecordBytesMismatch
    );
}
#[test]
fn binding_changes_and_receipts_bind_generation_and_epoch() {
    let a = binding();
    let ra = a.request().clone();
    let oa = created_observation(&a);
    let other_base = binding_for("/fixture-root/other-base", 1, TEST_TEXT_VERSION);
    assert_ne!(a, other_base);
    assert_eq!(bad(&a, other_base.request(), &oa), E::RequestMismatch);
    let b = binding_for(TEST_BASE, 5, TEST_TEXT_VERSION);
    assert_ne!(a, b);
    let ra_out = receipt(&a, &ra, &oa).expect("a");
    let rb_out = receipt(&b, b.request(), &oa).expect("b");
    assert_eq!((ra_out.generation(), ra_out.epoch()), (1, 1));
    assert_eq!((rb_out.generation(), rb_out.epoch()), (5, 5));
    let rebound = a.clone().with_invalidation_epoch(9).expect("epoch");
    assert_ne!(a, rebound);
    let rr = receipt(&rebound, &ra, &oa).expect("rebound");
    assert_eq!((rr.generation(), rr.epoch()), (1, 9));
    let text_changed = binding_for(TEST_BASE, 1, "fresh-root-confirmation-v2");
    assert_ne!(a, text_changed);
    let rt = receipt(&text_changed, &ra, &oa).expect("text");
    assert_eq!(rt.binding(), &text_changed);
    assert_eq!(rt.binding().text_version(), b"fresh-root-confirmation-v2");
}
#[test]
fn debug_names_never_reveal_raw_paths_record_bytes_or_text_version() {
    let secret = binding_for("/fixture-root/private-sentinel", 3, "text-sentinel");
    let o = created_observation(&secret);
    let r = secret.request();
    let receipt = receipt(&secret, r, &o).expect("receipt");
    let ob = observation_binding_for("/fixture-root/private-sentinel");
    let observed = observation_for_raw(ob.target_raw().as_bytes(), false, false);
    let outcome = Observe::Observed(observed.clone());
    let snap = validate_observed_outcome(&ob, ob.request(), &outcome).expect("snapshot");
    let file = File::new(true, record_bytes(&secret)).expect("bounded");
    for debug in [
        format!("{secret:?}"),
        format!("{r:?}"),
        format!("{ob:?}"),
        format!("{o:?}"),
        format!("{receipt:?}"),
        format!("{snap:?}"),
        format!("{file:?}"),
    ] {
        assert!(!debug.contains("private-sentinel"));
        assert!(!debug.contains("text-sentinel"));
        assert!(!debug.contains("nekooffice"));
    }
    let error = bad(&secret, r, &observed);
    assert!(!error.to_string().contains("private-sentinel"));
    assert!(!format!("{error:?}").contains("private-sentinel"));
}
