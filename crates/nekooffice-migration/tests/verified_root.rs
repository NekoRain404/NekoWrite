//! NKO-129/118/119 minimal VerifiedRoot binding tests.
//! Binding only re-proves a complete unique three-role check snapshot and
//! derives the expected root record; it carries no fd and grants no OS authority.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;

use nekooffice_migration::fresh_root::{ROOT_RECORD_LEAF, RootRecord};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, RootUseMode, StartupEnvironment, VerifiedRootBinding,
    VerifiedRootBindingError, plan_from_environment,
};

const BASE: &str = "/fixture-root/verified-roots";
const TARGET: &str = "/fixture-root/verified-roots/nekooffice";

fn preflight_for(base: &str) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid preflight fixture")
}

fn outcomes_with(preflight: &Preflight, statuses: [CandidateStatus; 3]) -> Vec<CandidateOutcome> {
    preflight
        .targets()
        .into_iter()
        .zip(statuses)
        .map(|(target, status)| CandidateOutcome {
            id: target.id,
            status,
        })
        .collect()
}

fn all_absent(preflight: &Preflight) -> Vec<CandidateOutcome> {
    outcomes_with(
        preflight,
        [
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ],
    )
}

fn new_only(preflight: &Preflight) -> Vec<CandidateOutcome> {
    outcomes_with(
        preflight,
        [
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ],
    )
}

fn create_binding(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
) -> Result<VerifiedRootBinding, VerifiedRootBindingError> {
    VerifiedRootBinding::from_checked_absent(preflight, outcomes, generation, epoch)
}

fn verify_binding(
    preflight: &Preflight,
    outcomes: &[CandidateOutcome],
    generation: u64,
    epoch: u64,
) -> Result<VerifiedRootBinding, VerifiedRootBindingError> {
    VerifiedRootBinding::from_checked_new_existing(preflight, outcomes, generation, epoch)
}

#[test]
fn create_binding_derives_fixed_target_guards_and_expected_record() {
    let preflight = preflight_for(BASE);
    let binding = create_binding(&preflight, &all_absent(&preflight), 7, 9).expect("binding");
    assert_eq!(binding.mode(), RootUseMode::CreateFresh);
    assert_eq!(binding.generation(), 7);
    assert_eq!(binding.epoch(), 9);
    assert_eq!(binding.target_raw().as_bytes(), TARGET.as_bytes());
    let targets = binding.targets_raw();
    assert_eq!(targets[0].as_bytes(), TARGET.as_bytes());
    assert_eq!(
        targets[1].as_bytes(),
        format!("{BASE}/dev.nekowite.app").as_bytes()
    );
    assert_eq!(
        targets[2].as_bytes(),
        format!("{BASE}/nekooffice.migration").as_bytes()
    );
    let request = binding.request();
    assert_eq!(request.base().as_bytes(), BASE.as_bytes());
    assert_eq!(request.target_leaf().as_bytes(), b"nekooffice");
    assert_eq!(request.target_path().as_bytes(), TARGET.as_bytes());
    assert_eq!(request.guard_leaves()[0].as_bytes(), b"dev.nekowite.app");
    assert_eq!(
        request.guard_leaves()[1].as_bytes(),
        b"nekooffice.migration"
    );
    let expected = RootRecord::fresh_empty(TARGET.as_bytes())
        .expect("record")
        .encode();
    assert_eq!(request.record_bytes(), expected);
    let decoded = RootRecord::decode(request.record_bytes()).expect("valid expected record");
    assert_eq!(decoded.target_raw(), TARGET.as_bytes());
    assert_eq!(ROOT_RECORD_LEAF, ".nekooffice-root");
}

#[test]
fn verify_binding_requires_exact_new_only_snapshot() {
    let preflight = preflight_for(BASE);
    let binding = verify_binding(&preflight, &new_only(&preflight), 2, 3).expect("binding");
    assert_eq!(binding.mode(), RootUseMode::VerifyExisting);
    assert_eq!(binding.generation(), 2);
    assert_eq!(binding.epoch(), 3);
    assert_eq!(
        binding.request().record_bytes(),
        RootRecord::fresh_empty(TARGET.as_bytes())
            .expect("record")
            .encode()
    );
}

#[test]
fn create_rejects_non_all_absent_or_malformed_outcomes() {
    let preflight = preflight_for(BASE);
    let absent = all_absent(&preflight);
    assert_eq!(
        create_binding(&preflight, &new_only(&preflight), 1, 1),
        Err(VerifiedRootBindingError::NotCheckedAbsent)
    );
    let legacy = outcomes_with(
        &preflight,
        [
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ],
    );
    assert_eq!(
        create_binding(&preflight, &legacy, 1, 1),
        Err(VerifiedRootBindingError::NotCheckedAbsent)
    );
    let marker = outcomes_with(
        &preflight,
        [
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
        ],
    );
    assert_eq!(
        create_binding(&preflight, &marker, 1, 1),
        Err(VerifiedRootBindingError::NotCheckedAbsent)
    );
    let failed = outcomes_with(
        &preflight,
        [
            CandidateStatus::Failed("probe".to_owned()),
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ],
    );
    assert_eq!(
        create_binding(&preflight, &failed, 1, 1),
        Err(VerifiedRootBindingError::NotCheckedAbsent)
    );
    assert_eq!(
        create_binding(&preflight, &absent[..2], 1, 1),
        Err(VerifiedRootBindingError::OutcomeCount)
    );
    assert!(create_binding(&preflight, &[], 1, 1).is_err());
}

#[test]
fn create_rejects_order_roles_duplicates_and_unknown_ids() {
    let preflight = preflight_for(BASE);
    let swapped = {
        let mut values = all_absent(&preflight);
        values.swap(0, 1);
        values
    };
    assert_eq!(
        create_binding(&preflight, &swapped, 1, 1),
        Err(VerifiedRootBindingError::OutcomeOrderMismatch)
    );
    let duplicate = {
        let mut values = all_absent(&preflight);
        values[1].id = values[0].id;
        values
    };
    assert!(create_binding(&preflight, &duplicate, 1, 1).is_err());
    let unknown = {
        let mut values = all_absent(&preflight);
        values[2].id = "unexpected";
        values
    };
    assert_eq!(
        create_binding(&preflight, &unknown, 1, 1),
        Err(VerifiedRootBindingError::OutcomeRoleMismatch)
    );
}

#[test]
fn create_rejects_zero_generation_and_zero_epoch() {
    let preflight = preflight_for(BASE);
    let absent = all_absent(&preflight);
    assert_eq!(
        create_binding(&preflight, &absent, 0, 1),
        Err(VerifiedRootBindingError::ZeroGeneration)
    );
    assert_eq!(
        create_binding(&preflight, &absent, 1, 0),
        Err(VerifiedRootBindingError::ZeroEpoch)
    );
}

#[test]
fn verify_rejects_every_other_status_shape_and_zero_values() {
    let preflight = preflight_for(BASE);
    let shapes = [
        all_absent(&preflight),
        outcomes_with(
            &preflight,
            [
                CandidateStatus::Absent,
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
            ],
        ),
        outcomes_with(
            &preflight,
            [
                CandidateStatus::PresentUnverified,
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
            ],
        ),
        outcomes_with(
            &preflight,
            [
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
                CandidateStatus::PresentUnverified,
            ],
        ),
        outcomes_with(
            &preflight,
            [
                CandidateStatus::Failed("probe".to_owned()),
                CandidateStatus::Absent,
                CandidateStatus::Absent,
            ],
        ),
    ];
    for outcomes in shapes {
        assert_eq!(
            verify_binding(&preflight, &outcomes, 1, 1),
            Err(VerifiedRootBindingError::NotCheckedNewExisting)
        );
    }
    let new_only = new_only(&preflight);
    assert_eq!(
        verify_binding(&preflight, &new_only, 0, 1),
        Err(VerifiedRootBindingError::ZeroGeneration)
    );
    assert_eq!(
        verify_binding(&preflight, &new_only, 1, 0),
        Err(VerifiedRootBindingError::ZeroEpoch)
    );
    let mut swapped = new_only.clone();
    swapped.swap(0, 1);
    assert_eq!(
        verify_binding(&preflight, &swapped, 1, 1),
        Err(VerifiedRootBindingError::OutcomeOrderMismatch)
    );
}

#[test]
fn debug_exposes_no_paths_record_bytes_or_fd() {
    let preflight = preflight_for(BASE);
    let binding = create_binding(&preflight, &all_absent(&preflight), 5, 6).expect("binding");
    let debug = format!("{binding:?}");
    assert!(
        debug.starts_with("VerifiedRootBinding(target_len="),
        "{debug}"
    );
    assert!(!debug.contains(BASE), "{debug}");
    assert!(!debug.contains("nekooffice-root"), "{debug}");
    assert!(!debug.contains("NKOROOT"), "{debug}");
    assert!(!debug.contains("nekooffice.migration"), "{debug}");
    let verify = verify_binding(&preflight, &new_only(&preflight), 1, 2).expect("binding");
    let debug = format!("{verify:?}");
    assert!(
        debug.starts_with("VerifiedRootBinding(target_len="),
        "{debug}"
    );
    assert!(!debug.contains(BASE), "{debug}");
}
