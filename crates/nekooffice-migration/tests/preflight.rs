//! NKO-118 read-only migration preflight: fixed probe targets, raw path bytes,
//! non-short-circuit discovery and pure summary precedence.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::Mutex;

use nekooffice_migration::preflight::{
    MIGRATION_MARKER_ID, MIGRATION_MARKER_LABEL, Preflight, PreflightError, PreflightSummary,
};
use nekooffice_migration::{
    CandidateOutcome, CandidateRoot, CandidateStatus, ConfigurationFailure,
    ConfigurationFailureReason, ConfigurationSubject, DiscoveryCandidate, LEGACY_CANDIDATE_ID,
    NEKOFFICE_CANDIDATE_ID, RootPresence, RootProbe, RootProbeError, StartupEnvironment,
    StartupPlan, discover_read_only, plan_from_environment,
};

fn valid_plan(base: &str) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn raw_targets(preflight: &Preflight) -> Vec<(&'static str, Vec<u8>)> {
    preflight
        .targets()
        .into_iter()
        .map(|target| (target.id, target.root.as_os_str().as_bytes().to_vec()))
        .collect()
}

fn present(present: bool) -> CandidateStatus {
    if present {
        CandidateStatus::PresentUnverified
    } else {
        CandidateStatus::Absent
    }
}

fn outcomes(
    new: CandidateStatus,
    legacy: CandidateStatus,
    marker: CandidateStatus,
) -> Vec<CandidateOutcome> {
    vec![
        CandidateOutcome {
            id: NEKOFFICE_CANDIDATE_ID,
            status: new,
        },
        CandidateOutcome {
            id: LEGACY_CANDIDATE_ID,
            status: legacy,
        },
        CandidateOutcome {
            id: MIGRATION_MARKER_ID,
            status: marker,
        },
    ]
}

struct FakeRootProbe {
    seen: Mutex<Vec<Vec<u8>>>,
    results: Mutex<VecDeque<Result<RootPresence, RootProbeError>>>,
}

impl FakeRootProbe {
    fn new(results: Vec<Result<RootPresence, RootProbeError>>) -> Self {
        Self {
            seen: Mutex::new(Vec::new()),
            results: Mutex::new(results.into()),
        }
    }

    fn seen(&self) -> Vec<Vec<u8>> {
        self.seen.lock().expect("seen lock").clone()
    }
}

impl RootProbe for FakeRootProbe {
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        self.seen
            .lock()
            .expect("seen lock")
            .push(root.as_os_str().as_bytes().to_vec());
        self.results
            .lock()
            .expect("results lock")
            .pop_front()
            .expect("scripted probe result")
    }
}

#[test]
fn targets_are_fixed_three_in_order_and_leave_plan_candidates_unchanged() {
    let plan = valid_plan("/srv/xdg/");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");

    assert_eq!(
        raw_targets(&preflight),
        vec![
            (NEKOFFICE_CANDIDATE_ID, b"/srv/xdg/nekooffice".to_vec()),
            (LEGACY_CANDIDATE_ID, b"/srv/xdg/dev.nekowite.app".to_vec()),
            (
                MIGRATION_MARKER_ID,
                b"/srv/xdg/nekooffice.migration".to_vec()
            ),
        ]
    );
    assert_eq!(preflight.targets().len(), 3);
    let ids: Vec<_> = preflight.targets().into_iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        vec![
            NEKOFFICE_CANDIDATE_ID,
            LEGACY_CANDIDATE_ID,
            MIGRATION_MARKER_ID
        ]
    );
    let marker = preflight
        .targets()
        .into_iter()
        .find(|target| target.id == MIGRATION_MARKER_ID)
        .expect("marker target");
    assert_eq!(marker.id, "nekooffice.migration");
    assert_eq!(MIGRATION_MARKER_ID, "nekooffice.migration");
    assert_eq!(
        marker.root.escaped_display(),
        "/srv/xdg/nekooffice.migration"
    );
    assert!(
        MIGRATION_MARKER_LABEL.contains("nekooffice.migration"),
        "{MIGRATION_MARKER_LABEL}"
    );
    assert!(
        !plan
            .candidates
            .iter()
            .any(|candidate| candidate.id == MIGRATION_MARKER_ID),
        "marker must never be inserted into plan candidates"
    );

    // Existing public plan API stays limited to the two original roots.
    assert_eq!(plan.candidates.len(), 2);
    assert_eq!(
        plan.candidates
            .iter()
            .map(|candidate| (candidate.id, candidate.label))
            .collect::<Vec<_>>(),
        vec![
            (NEKOFFICE_CANDIDATE_ID, plan.candidates[0].label),
            (LEGACY_CANDIDATE_ID, plan.candidates[1].label),
        ]
    );
    let plan_targets = plan.probe_targets();
    assert_eq!(plan_targets.len(), 2);
    let preflight_targets = preflight.targets();
    assert_eq!(plan_targets[0], preflight_targets[0]);
    assert_eq!(plan_targets[1], preflight_targets[1]);
}

#[test]
fn marker_derivation_preserves_raw_non_utf8_and_edge_base_bytes() {
    let raw_base = OsString::from_vec(b"/tmp/\xff data".to_vec());
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(raw_base),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    let preflight = Preflight::from_plan(&plan).expect("raw byte plan has a preflight");
    assert_eq!(
        raw_targets(&preflight),
        vec![
            (
                NEKOFFICE_CANDIDATE_ID,
                b"/tmp/\xff data/nekooffice".to_vec()
            ),
            (
                LEGACY_CANDIDATE_ID,
                b"/tmp/\xff data/dev.nekowite.app".to_vec()
            ),
            (
                MIGRATION_MARKER_ID,
                b"/tmp/\xff data/nekooffice.migration".to_vec()
            ),
        ]
    );
    let marker = preflight
        .targets()
        .into_iter()
        .find(|target| target.id == MIGRATION_MARKER_ID)
        .expect("marker target");
    assert_eq!(
        marker.root.escaped_display(),
        "/tmp/\\xFF data/nekooffice.migration"
    );

    // A base of `/` must still derive a valid sibling marker without a
    // doubled slash or a lossy rewrite.
    let root_plan = valid_plan("/");
    let root_preflight = Preflight::from_plan(&root_plan).expect("root base plan");
    assert_eq!(
        raw_targets(&root_preflight),
        vec![
            (NEKOFFICE_CANDIDATE_ID, b"/nekooffice".to_vec()),
            (LEGACY_CANDIDATE_ID, b"/dev.nekowite.app".to_vec()),
            (MIGRATION_MARKER_ID, b"/nekooffice.migration".to_vec()),
        ]
    );

    // The HOME fallback produces the same sibling marker under the fallback base.
    let fallback_plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: None,
        home: Some(OsString::from("/home/user")),
    });
    let fallback = Preflight::from_plan(&fallback_plan).expect("home fallback plan");
    assert_eq!(
        raw_targets(&fallback),
        vec![
            (
                NEKOFFICE_CANDIDATE_ID,
                b"/home/user/.local/share/nekooffice".to_vec()
            ),
            (
                LEGACY_CANDIDATE_ID,
                b"/home/user/.local/share/dev.nekowite.app".to_vec()
            ),
            (
                MIGRATION_MARKER_ID,
                b"/home/user/.local/share/nekooffice.migration".to_vec()
            ),
        ]
    );
}

#[test]
fn from_plan_rejects_failed_configuration_and_malformed_candidate_sets() {
    let failed = plan_from_environment(StartupEnvironment {
        xdg_data_home: None,
        home: None,
    });
    assert_eq!(
        Preflight::from_plan(&failed),
        Err(PreflightError::ConfigurationFailed)
    );

    let empty = StartupPlan::empty();
    assert_eq!(
        Preflight::from_plan(&empty),
        Err(PreflightError::MissingCandidate {
            id: NEKOFFICE_CANDIDATE_ID
        })
    );

    let mut with_failure = valid_plan("/srv/xdg");
    with_failure.configuration_failure = Some(ConfigurationFailure {
        subject: ConfigurationSubject::Home,
        path: None,
        reason: ConfigurationFailureReason::Missing,
    });
    assert_eq!(
        Preflight::from_plan(&with_failure),
        Err(PreflightError::ConfigurationFailed)
    );

    let mut missing_legacy = valid_plan("/srv/xdg");
    missing_legacy.candidates.pop();
    assert_eq!(
        Preflight::from_plan(&missing_legacy),
        Err(PreflightError::MissingCandidate {
            id: LEGACY_CANDIDATE_ID
        })
    );

    let mut missing_new = valid_plan("/srv/xdg");
    missing_new.candidates.remove(0);
    assert_eq!(
        Preflight::from_plan(&missing_new),
        Err(PreflightError::MissingCandidate {
            id: NEKOFFICE_CANDIDATE_ID
        })
    );

    let mut unexpected = valid_plan("/srv/xdg");
    unexpected.candidates.push(DiscoveryCandidate {
        id: "unexpected",
        label: "Unexpected",
        root: CandidateRoot::new("/srv/xdg/unexpected").expect("valid root"),
    });
    assert_eq!(
        Preflight::from_plan(&unexpected),
        Err(PreflightError::UnexpectedCandidate { id: "unexpected" })
    );

    let mut duplicate_new = valid_plan("/srv/xdg");
    let repeated = duplicate_new.candidates[0].clone();
    duplicate_new.candidates[1] = repeated;
    assert_eq!(
        Preflight::from_plan(&duplicate_new),
        Err(PreflightError::DuplicateCandidate {
            id: NEKOFFICE_CANDIDATE_ID
        })
    );

    let mut duplicate_legacy = valid_plan("/srv/xdg");
    let repeated = duplicate_legacy.candidates[1].clone();
    duplicate_legacy.candidates[0] = repeated;
    assert_eq!(
        Preflight::from_plan(&duplicate_legacy),
        Err(PreflightError::DuplicateCandidate {
            id: LEGACY_CANDIDATE_ID
        })
    );

    let mut swapped = valid_plan("/srv/xdg");
    swapped.candidates.swap(0, 1);
    assert_eq!(
        Preflight::from_plan(&swapped),
        Err(PreflightError::CandidateOrderMismatch)
    );

    let mut wrong_leaf = valid_plan("/srv/xdg");
    wrong_leaf.candidates[0].root = CandidateRoot::new("/srv/xdg/other").expect("valid root");
    assert_eq!(
        Preflight::from_plan(&wrong_leaf),
        Err(PreflightError::CandidateRootMismatch {
            id: NEKOFFICE_CANDIDATE_ID
        })
    );

    let mut wrong_base = valid_plan("/srv/xdg");
    wrong_base.candidates[1].root =
        CandidateRoot::new("/srv/other/dev.nekowite.app").expect("valid root");
    assert_eq!(
        Preflight::from_plan(&wrong_base),
        Err(PreflightError::CandidateRootMismatch {
            id: LEGACY_CANDIDATE_ID
        })
    );
}

#[test]
fn summary_covers_all_eight_presence_combinations_in_precedence_order() {
    let plan = valid_plan("/srv/xdg");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");

    for new_present in [false, true] {
        for legacy_present in [false, true] {
            for marker_present in [false, true] {
                let result = preflight.summary(&outcomes(
                    present(new_present),
                    present(legacy_present),
                    present(marker_present),
                ));
                let expected = match (new_present, legacy_present, marker_present) {
                    (_, _, true) => PreflightSummary::ReconciliationRequired,
                    (true, true, false) => PreflightSummary::ConflictCheckRequired,
                    (true, false, false) => PreflightSummary::NewLocationNeedsVerification,
                    (false, true, false) => PreflightSummary::LegacyLocationNeedsMigrationReview,
                    (false, false, false) => PreflightSummary::CheckedTargetsAbsent,
                };
                assert_eq!(
                    result, expected,
                    "new={new_present} legacy={legacy_present} marker={marker_present}"
                );
            }
        }
    }
}

#[test]
fn failed_outcome_overrides_marker_presence_in_every_role() {
    let plan = valid_plan("/srv/xdg");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");

    for failed_index in 0..3 {
        let mut candidate_outcomes = outcomes(
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified,
        );
        candidate_outcomes[failed_index].status =
            CandidateStatus::Failed("Permission denied (os error 13)".to_owned());
        assert_eq!(
            preflight.summary(&candidate_outcomes),
            PreflightSummary::Indeterminate,
            "failed role index {failed_index} must override marker presence"
        );
    }

    for failed_status in [
        CandidateStatus::Failed("Not a directory".to_owned()),
        CandidateStatus::Failed(String::new()),
    ] {
        let candidate_outcomes = outcomes(
            CandidateStatus::Absent,
            failed_status.clone(),
            CandidateStatus::PresentUnverified,
        );
        assert_eq!(
            preflight.summary(&candidate_outcomes),
            PreflightSummary::Indeterminate
        );
    }
}

#[test]
fn summary_marks_unknown_duplicate_or_missing_outcome_sets_indeterminate() {
    let plan = valid_plan("/srv/xdg");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");

    assert_eq!(preflight.summary(&[]), PreflightSummary::Indeterminate);

    let complete = outcomes(
        CandidateStatus::Absent,
        CandidateStatus::Absent,
        CandidateStatus::Absent,
    );
    for missing_index in 0..3 {
        let mut partial = complete.clone();
        partial.remove(missing_index);
        assert_eq!(
            preflight.summary(&partial),
            PreflightSummary::Indeterminate,
            "missing role index {missing_index}"
        );
    }

    let mut unknown = complete.clone();
    unknown[2] = CandidateOutcome {
        id: "unexpected",
        status: CandidateStatus::Absent,
    };
    assert_eq!(preflight.summary(&unknown), PreflightSummary::Indeterminate);

    let mut extra_unknown = complete.clone();
    extra_unknown.push(CandidateOutcome {
        id: "unexpected",
        status: CandidateStatus::Absent,
    });
    assert_eq!(
        preflight.summary(&extra_unknown),
        PreflightSummary::Indeterminate
    );

    for duplicate_index in 0..3 {
        let mut duplicated = complete.clone();
        duplicated.push(complete[duplicate_index].clone());
        assert_eq!(
            preflight.summary(&duplicated),
            PreflightSummary::Indeterminate,
            "duplicate role index {duplicate_index}"
        );
    }

    let mut duplicate_replacing_one = complete.clone();
    duplicate_replacing_one[0] = duplicate_replacing_one[1].clone();
    assert_eq!(
        preflight.summary(&duplicate_replacing_one),
        PreflightSummary::Indeterminate
    );

    // A complete and unique set is classified by role ID, independent of
    // outcome row order.
    let mut reordered = complete.clone();
    reordered.reverse();
    assert_eq!(
        preflight.summary(&reordered),
        PreflightSummary::CheckedTargetsAbsent
    );
    let reordered_with_marker = {
        let mut set = outcomes(
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
        );
        set.rotate_left(1);
        set
    };
    assert_eq!(
        preflight.summary(&reordered_with_marker),
        PreflightSummary::ReconciliationRequired
    );
}

#[test]
fn discovery_probes_all_three_targets_once_in_order_without_short_circuit() {
    let plan = valid_plan("/srv/xdg");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");
    let targets = preflight.targets();
    let expected_seen: Vec<Vec<u8>> = targets
        .iter()
        .map(|target| target.root.as_os_str().as_bytes().to_vec())
        .collect();

    let error_message = "Permission denied (os error 13)";
    let scripts: [Vec<Result<RootPresence, RootProbeError>>; 3] = [
        vec![
            Err(RootProbeError::new(error_message)),
            Ok(RootPresence::PresentUnverified),
            Ok(RootPresence::PresentUnverified),
        ],
        vec![
            Ok(RootPresence::PresentUnverified),
            Err(RootProbeError::new(error_message)),
            Ok(RootPresence::Absent),
        ],
        vec![
            Ok(RootPresence::PresentUnverified),
            Ok(RootPresence::Absent),
            Err(RootProbeError::new(error_message)),
        ],
    ];
    for script in scripts {
        let probe = FakeRootProbe::new(script);
        let result = discover_read_only(&targets, &probe);
        assert_eq!(probe.seen(), expected_seen);
        assert_eq!(result.len(), 3);
        assert_eq!(
            result.iter().map(|outcome| outcome.id).collect::<Vec<_>>(),
            vec![
                NEKOFFICE_CANDIDATE_ID,
                LEGACY_CANDIDATE_ID,
                MIGRATION_MARKER_ID
            ]
        );
        assert!(
            result
                .iter()
                .any(|outcome| matches!(outcome.status, CandidateStatus::Failed(ref message) if message == error_message))
        );
        assert_eq!(preflight.summary(&result), PreflightSummary::Indeterminate);
    }
}

#[test]
fn discovery_preserves_absent_and_present_statuses_for_summary() {
    let plan = valid_plan("/srv/xdg");
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");
    let probe = FakeRootProbe::new(vec![
        Ok(RootPresence::Absent),
        Ok(RootPresence::PresentUnverified),
        Ok(RootPresence::Absent),
    ]);
    let result = discover_read_only(&preflight.targets(), &probe);
    assert_eq!(
        result,
        outcomes(
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent
        )
    );
    assert_eq!(
        preflight.summary(&result),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
}

#[test]
fn preflight_is_clone_eq_and_from_plan_does_not_mutate_probe_order() {
    let plan = valid_plan("/srv/xdg");
    let first = Preflight::from_plan(&plan).expect("valid plan");
    let second = first.clone();
    assert_eq!(first, second);
    let before = plan.probe_targets();
    let _preflight = Preflight::from_plan(&plan).expect("repeatable plan");
    assert_eq!(plan.probe_targets(), before);
    assert_eq!(before.len(), 2);
}
