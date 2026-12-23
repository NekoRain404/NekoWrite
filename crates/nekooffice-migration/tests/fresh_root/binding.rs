use super::fixture::{
    TEST_BASE, TEST_TEXT_VERSION, all_absent, binding, binding_for, preflight_for, record_bytes_for,
};
use nekooffice_migration::fresh_root::{
    FreshRootBinding, FreshRootBindingError as E, FreshRootEntry, FreshRootError as R,
    FreshRootObservationBinding, FreshRootRequest, MAX_ROOT_RECORD_BYTES,
    MAX_ROOT_RECORD_READ_BYTES, MAX_TEXT_VERSION_BYTES, ROOT_RECORD_SCHEMA_VERSION,
};
use nekooffice_migration::preflight::{Preflight, PreflightSummary};
use nekooffice_migration::{CandidateOutcome, CandidateStatus};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
type BR = Result<FreshRootBinding, E>;
fn cb(p: &Preflight, o: &[CandidateOutcome], g: u64, s: u16, t: &str) -> BR {
    FreshRootBinding::from_checked_absent(p, o, g, s, t)
}
fn req_record(base: &[u8], leaf: &[u8], record: &[u8]) -> Result<FreshRootRequest, R> {
    FreshRootRequest::new(
        OsString::from_vec(base.to_vec()),
        OsString::from_vec(leaf.to_vec()),
        "dev.nekowite.app",
        "nekooffice.migration",
        record.to_vec(),
    )
}
fn req(base: &[u8], leaf: &[u8]) -> Result<FreshRootRequest, R> {
    req_record(base, leaf, b"r")
}
fn req5(b: &str, l: &str, g1: &str, g2: &str, r: &[u8]) -> Result<FreshRootRequest, R> {
    FreshRootRequest::new(b, l, g1, g2, r.to_vec())
}
#[test]
fn request_validates_raw_base_leaf_record_bounds_and_no_raw_debug() {
    let root = req(b"/", b"nekooffice").expect("root base is allowed");
    assert_eq!(root.base().as_bytes(), b"/");
    assert_eq!(root.target_path().as_bytes(), b"/nekooffice");
    assert_eq!(root.record_bytes(), b"r");
    assert_eq!(root.max_record_read_bytes(), MAX_ROOT_RECORD_READ_BYTES);
    assert_eq!(root.max_record_read_bytes(), 4113);
    let leaves = root.guard_leaves();
    assert_eq!(leaves[0].as_bytes(), b"dev.nekowite.app");
    assert_eq!(leaves[1].as_bytes(), b"nekooffice.migration");
    let raw = b"/tmp/\xFF\xFE";
    let non_utf8 = req(raw, b"nekooffice").expect("raw bytes preserved");
    assert_eq!(non_utf8.base().as_bytes(), raw);
    assert_eq!(non_utf8.target_leaf().as_bytes(), b"nekooffice");
    for (base, expected) in [
        (b"".as_slice(), R::Empty),
        (b"/tmp/\0x", R::NulByte),
        (b"relative", R::Relative),
        (b"./relative", R::Relative),
        (b"/tmp/.", R::CurrentDirectory),
        (b"/tmp/./x", R::CurrentDirectory),
        (b"/tmp/..", R::ParentDirectory),
        (b"/tmp/../x", R::ParentDirectory),
        (b"/tmp//x", R::EmptySegment),
        (b"/tmp/", R::EmptySegment),
    ] {
        assert_eq!(req(base, b"nekooffice"), Err(expected), "{base:?}");
    }
    for (leaf, expected) in [
        (b"".as_slice(), R::Empty),
        (b"a/b", R::LeafSeparator),
        (b"a/", R::LeafSeparator),
        (b"/a", R::LeafSeparator),
        (b"a\0b", R::NulByte),
        (b".", R::CurrentDirectory),
        (b"..", R::ParentDirectory),
    ] {
        assert_eq!(req(b"/tmp/base", leaf), Err(expected), "{leaf:?}");
    }
    let err = req5("/b", "x", "x", "y", b"r").unwrap_err();
    assert_eq!(err, R::DuplicateLeaf);
    let err = req5("/b", "x", "y", "y", b"r").unwrap_err();
    assert_eq!(err, R::DuplicateLeaf);
    assert_eq!(FreshRootEntry::new("a/b").unwrap_err(), R::LeafSeparator);
    assert_eq!(FreshRootEntry::new("").unwrap_err(), R::Empty);
    let ok = req(format!("/{}", "a".repeat(4084)).as_bytes(), b"nekooffice").expect("4096");
    assert_eq!(ok.target_path().as_bytes().len(), 4096);
    let long = format!("/{}", "a".repeat(4085));
    let err = req(long.as_bytes(), b"nekooffice").unwrap_err();
    assert_eq!(err, R::TargetTooLong);
    assert_eq!(req_record(b"/b", b"n", b"").unwrap_err(), R::RecordEmpty);
    let max = vec![1u8; MAX_ROOT_RECORD_BYTES];
    let ok = req_record(b"/b", b"n", &max).expect("4112 record bytes");
    assert_eq!(ok.record_bytes().len(), 4112);
    let long = vec![1u8; MAX_ROOT_RECORD_BYTES + 1];
    let err = req_record(b"/b", b"n", &long).unwrap_err();
    assert_eq!(err, R::RecordTooLong);
    let secret = req_record(b"/b", b"n", b"private-sentinel-bytes").expect("valid");
    assert!(!format!("{secret:?}").contains("private-sentinel"));
}
#[test]
fn binding_from_checked_absent_requires_complete_unique_absent_outcomes() {
    let p = preflight_for(TEST_BASE);
    let o = all_absent(&p);
    let tv = TEST_TEXT_VERSION;
    let b = cb(&p, &o, 1, ROOT_RECORD_SCHEMA_VERSION, tv).expect("valid binding");
    assert_eq!(b.generation(), 1);
    assert_eq!(b.epoch(), 1);
    assert_eq!(b.schema_version(), ROOT_RECORD_SCHEMA_VERSION);
    assert_eq!(b.text_version(), tv.as_bytes());
    assert_eq!(b.request().base().as_bytes(), TEST_BASE.as_bytes());
    assert_eq!(b.request().target_leaf().as_bytes(), b"nekooffice");
    let guards = b.request().guard_leaves();
    assert_eq!(guards[0].as_bytes(), b"dev.nekowite.app");
    assert_eq!(guards[1].as_bytes(), b"nekooffice.migration");
    let target = format!("{TEST_BASE}/nekooffice");
    assert_eq!(b.target_raw().as_bytes(), target.as_bytes());
    assert_eq!(b.request().target_path().as_bytes(), target.as_bytes());
    let encoded = record_bytes_for(target.as_bytes());
    assert_eq!(b.request().record_bytes(), encoded);
    let dev = format!("{TEST_BASE}/dev.nekowite.app");
    let marker = format!("{TEST_BASE}/nekooffice.migration");
    let targets = b.targets_raw();
    assert_eq!(targets[1].as_bytes(), dev.as_bytes());
    assert_eq!(targets[2].as_bytes(), marker.as_bytes());
    let changed = |edit: &dyn Fn(&mut Vec<CandidateOutcome>)| {
        let mut values = o.clone();
        edit(&mut values);
        values
    };
    let absent = |id| CandidateOutcome {
        id,
        status: CandidateStatus::Absent,
    };
    let failures = [
        changed(&|v| v[2].status = CandidateStatus::PresentUnverified),
        o[..2].to_vec(),
        changed(&|v| v.push(o[0].clone())),
        changed(&|v| v[1].status = CandidateStatus::Failed("x".to_owned())),
        changed(&|v| v.push(absent("x"))),
        changed(&|v| v[0].status = CandidateStatus::PresentUnverified),
        changed(&|v| v[1].status = CandidateStatus::PresentUnverified),
        Vec::new(),
    ];
    for changed in failures {
        let result = cb(&p, &changed, 1, ROOT_RECORD_SCHEMA_VERSION, tv);
        assert_eq!(result, Err(E::NotCheckedAbsent), "{changed:?}");
    }
}
#[test]
fn observation_binding_derives_positions_for_cold_start_without_absent_gate() {
    let p = preflight_for(TEST_BASE);
    let ob = FreshRootObservationBinding::from_preflight(&p).expect("observation binding");
    let target = format!("{TEST_BASE}/nekooffice");
    let marker = format!("{TEST_BASE}/nekooffice.migration");
    assert_eq!(ob.request().base().as_bytes(), TEST_BASE.as_bytes());
    assert_eq!(ob.target_raw().as_bytes(), target.as_bytes());
    assert_eq!(ob.targets_raw()[2].as_bytes(), marker.as_bytes());
    let encoded = record_bytes_for(target.as_bytes());
    assert_eq!(ob.request().record_bytes(), encoded);
    assert_eq!(FreshRootObservationBinding::from_preflight(&p).unwrap(), ob);
    let mut outcomes = all_absent(&p);
    outcomes[0].status = CandidateStatus::PresentUnverified;
    assert_eq!(
        p.summary(&outcomes),
        PreflightSummary::NewLocationNeedsVerification
    );
    let cold = FreshRootObservationBinding::from_preflight(&p).expect("cold positions");
    assert_eq!(cold, ob);
    let created = cb(
        &p,
        &outcomes,
        1,
        ROOT_RECORD_SCHEMA_VERSION,
        TEST_TEXT_VERSION,
    );
    assert_eq!(created, Err(E::NotCheckedAbsent));
}
#[test]
fn binding_rejects_invalid_generation_epoch_schema_and_text_version() {
    let p = preflight_for(TEST_BASE);
    let o = all_absent(&p);
    let tv = TEST_TEXT_VERSION;
    assert_eq!(cb(&p, &o, 0, 1, tv), Err(E::ZeroGeneration));
    for schema in [0, 2, u16::MAX] {
        assert_eq!(cb(&p, &o, 1, schema, tv), Err(E::UnsupportedSchema));
    }
    assert_eq!(cb(&p, &o, 1, 1, ""), Err(E::EmptyTextVersion));
    let long = "v".repeat(MAX_TEXT_VERSION_BYTES + 1);
    assert_eq!(cb(&p, &o, 1, 1, &long), Err(E::TextVersionTooLong));
    let max = "v".repeat(MAX_TEXT_VERSION_BYTES);
    let bound = cb(&p, &o, 7, 1, &max).expect("max text");
    assert_eq!((bound.generation(), bound.epoch()), (7, 7));
    let rebound = bound.clone().with_invalidation_epoch(11).expect("epoch");
    assert_eq!((rebound.generation(), rebound.epoch()), (7, 11));
    assert_ne!(bound, rebound);
    assert_eq!(bound.with_invalidation_epoch(0), Err(E::ZeroEpoch));
}
#[test]
fn binding_derives_root_base_and_changes_with_every_bound_field() {
    let root = binding_for("/", 1, TEST_TEXT_VERSION);
    assert_eq!(root.request().base().as_bytes(), b"/");
    assert_eq!(root.target_raw().as_bytes(), b"/nekooffice");
    assert_eq!(root.targets_raw()[2].as_bytes(), b"/nekooffice.migration");
    let a = binding_for(TEST_BASE, 1, TEST_TEXT_VERSION);
    let other_base = binding_for("/fixture-root/other-base", 1, TEST_TEXT_VERSION);
    assert_ne!(a, other_base);
    let other_gen = binding_for(TEST_BASE, 2, TEST_TEXT_VERSION);
    assert_ne!(a, other_gen);
    assert_eq!(other_gen.generation(), 2);
    let other_epoch = a.clone().with_invalidation_epoch(9).expect("epoch");
    assert_ne!(a, other_epoch);
    let other_text = binding_for(TEST_BASE, 1, "fresh-root-confirmation-v2");
    assert_ne!(a, other_text);
    assert_eq!(other_text.text_version(), b"fresh-root-confirmation-v2");
    assert_eq!(binding(), a);
    let debug = format!("{a:?}");
    assert!(!debug.contains("nko129-private"));
    assert!(!debug.contains(TEST_TEXT_VERSION));
    assert!(!format!("{other_base:?}").contains("other-base"));
    let p = preflight_for("/fixture-root/secret-sentinel");
    let error = cb(&p, &[], 1, ROOT_RECORD_SCHEMA_VERSION, TEST_TEXT_VERSION)
        .expect_err("absent gate rejects");
    assert!(!format!("{error:?}").contains("secret-sentinel"));
    assert!(!error.to_string().contains("secret-sentinel"));
}
