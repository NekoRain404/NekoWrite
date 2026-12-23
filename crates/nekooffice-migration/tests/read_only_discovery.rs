//! NKO-129 read-only discovery: pure environment parsing and probe mapping.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::sync::Mutex;

use nekooffice_migration::{
    CandidateRootError, CandidateStatus, ConfigurationFailureReason, ConfigurationSubject,
    HOME_ENV, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID, ProbeTarget, RootPresence, RootProbe,
    RootProbeError, StartupEnvironment, StartupPlan, StartupWarning, XDG_DATA_HOME_ENV,
    discover_read_only, plan_from_environment,
};

fn valid_plan() -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("/srv/xdg")),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    assert_eq!(plan.candidates.len(), 2);
    plan
}

fn candidate_ids(plan: &StartupPlan) -> Vec<&'static str> {
    plan.candidates
        .iter()
        .map(|candidate| candidate.id)
        .collect()
}

fn candidate_paths(plan: &StartupPlan) -> Vec<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    plan.candidates
        .iter()
        .map(|candidate| candidate.root.as_os_str().as_bytes().to_vec())
        .collect()
}

#[test]
fn unset_and_empty_xdg_use_absolute_home_local_share_in_candidate_order() {
    for xdg_data_home in [None, Some(OsString::new())] {
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home,
            home: Some(OsString::from("/home/user")),
        });
        assert_eq!(
            candidate_ids(&plan),
            vec![NEKOFFICE_CANDIDATE_ID, LEGACY_CANDIDATE_ID]
        );
        assert_eq!(
            candidate_paths(&plan),
            vec![
                b"/home/user/.local/share/nekooffice".to_vec(),
                b"/home/user/.local/share/dev.nekowite.app".to_vec(),
            ]
        );
        assert!(plan.warnings.is_empty());
        assert!(plan.configuration_failure.is_none());
    }
}

#[test]
fn absolute_xdg_wins_over_home_and_trailing_slash_is_not_doubled() {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("/srv/xdg/")),
        home: Some(OsString::from("relative-home-is-unused")),
    });
    assert_eq!(
        candidate_ids(&plan),
        vec![NEKOFFICE_CANDIDATE_ID, LEGACY_CANDIDATE_ID]
    );
    assert_eq!(
        candidate_paths(&plan),
        vec![
            b"/srv/xdg/nekooffice".to_vec(),
            b"/srv/xdg/dev.nekowite.app".to_vec(),
        ]
    );
    assert!(plan.warnings.is_empty());
    assert!(plan.configuration_failure.is_none());
}

#[test]
fn relative_xdg_is_ignored_with_a_visible_warning_and_home_fallback() {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("relative/xdg")),
        home: Some(OsString::from("/home/user")),
    });
    assert_eq!(plan.warnings.len(), 1);
    assert_eq!(
        plan.warnings[0],
        StartupWarning::RelativeXdgDataHomeIgnored {
            path: OsString::from("relative/xdg")
        }
    );
    let warning = plan.warnings[0].message();
    assert!(warning.contains(XDG_DATA_HOME_ENV), "{warning}");
    assert!(warning.contains("relative/xdg"), "{warning}");
    assert_eq!(
        candidate_paths(&plan),
        vec![
            b"/home/user/.local/share/nekooffice".to_vec(),
            b"/home/user/.local/share/dev.nekowite.app".to_vec(),
        ]
    );
    assert!(plan.configuration_failure.is_none());
}

#[test]
fn invalid_home_missing_empty_or_relative_produces_a_failed_configuration_row() {
    let cases = [
        (None, ConfigurationFailureReason::Missing, None),
        (
            Some(OsString::new()),
            ConfigurationFailureReason::Empty,
            Some(OsString::new()),
        ),
        (
            Some(OsString::from("relative/home")),
            ConfigurationFailureReason::Relative,
            Some(OsString::from("relative/home")),
        ),
    ];
    for (home, reason, expected_path) in cases {
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: None,
            home,
        });
        assert!(plan.candidates.is_empty());
        let failure = plan
            .configuration_failure
            .expect("invalid HOME must be a configuration failure, not absent data");
        assert_eq!(failure.subject, ConfigurationSubject::Home);
        assert_eq!(failure.reason, reason);
        assert_eq!(failure.path, expected_path);
        let message = failure.message();
        assert!(message.contains(HOME_ENV), "{message}");
        assert!(failure.display_path().contains(HOME_ENV) || failure.path.is_some());
    }
}

#[test]
fn invalid_absolute_base_path_fails_configuration_instead_of_normalizing() {
    for (xdg, home, subject, reason) in [
        (
            Some("/tmp/../xdg"),
            None,
            ConfigurationSubject::XdgDataHome,
            ConfigurationFailureReason::InvalidPath(CandidateRootError::ParentDirectory),
        ),
        (
            None,
            Some("/tmp/./home"),
            ConfigurationSubject::Home,
            ConfigurationFailureReason::InvalidPath(CandidateRootError::CurrentDirectory),
        ),
    ] {
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: xdg.map(OsString::from),
            home: home.map(OsString::from),
        });
        assert!(plan.candidates.is_empty());
        let failure = plan
            .configuration_failure
            .expect("invalid base must produce a failed configuration row");
        assert_eq!(failure.subject, subject);
        assert_eq!(failure.reason, reason);
        assert!(failure.path.is_some());
        assert!(failure.display_path().contains("..") || failure.display_path().contains("."));
        let message = failure.message();
        assert!(message.contains(subject.name()), "{message}");
    }
}

#[test]
fn nul_and_relative_non_utf8_values_stay_raw_until_presentation() {
    let xdg_raw = OsString::from_vec(b"/tmp/\xff".to_vec());
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(xdg_raw.clone()),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    use std::os::unix::ffi::OsStrExt;
    assert_eq!(
        plan.candidates[0].root.as_os_str().as_bytes(),
        b"/tmp/\xff/nekooffice"
    );
    assert_eq!(
        plan.candidates[0].root.escaped_display(),
        "/tmp/\\xFF/nekooffice"
    );

    let relative_raw = OsString::from_vec(b"rel/\xff/xdg".to_vec());
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(relative_raw),
        home: Some(OsString::from("/home/user")),
    });
    let warning = plan.warnings[0].message();
    assert!(warning.contains("rel/\\xFF/xdg"), "{warning}");

    let nul_xdg = OsString::from_vec(b"/tmp/\0xdg".to_vec());
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(nul_xdg),
        home: None,
    });
    let failure = plan.configuration_failure.expect("NUL base must fail");
    assert_eq!(
        failure.reason,
        ConfigurationFailureReason::InvalidPath(CandidateRootError::NulByte)
    );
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
}

impl RootProbe for FakeRootProbe {
    fn probe(
        &self,
        root: &nekooffice_migration::CandidateRoot,
    ) -> Result<RootPresence, RootProbeError> {
        use std::os::unix::ffi::OsStrExt;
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
fn discovery_maps_absent_present_and_probe_errors_in_order() {
    let plan = valid_plan();
    let targets: Vec<ProbeTarget> = plan.probe_targets();
    let probe = FakeRootProbe::new(vec![
        Ok(RootPresence::PresentUnverified),
        Err(RootProbeError::new("Permission denied (os error 13)")),
    ]);
    let outcomes = discover_read_only(&targets, &probe);
    assert_eq!(
        outcomes
            .iter()
            .map(|outcome| (outcome.id, &outcome.status))
            .collect::<Vec<_>>(),
        vec![
            (NEKOFFICE_CANDIDATE_ID, &CandidateStatus::PresentUnverified),
            (
                LEGACY_CANDIDATE_ID,
                &CandidateStatus::Failed("Permission denied (os error 13)".to_owned())
            ),
        ]
    );
    assert_eq!(
        *probe.seen.lock().expect("seen lock"),
        candidate_paths(&plan)
    );
}

#[test]
fn discovery_maps_absent_explicitly_and_never_from_error() {
    let plan = valid_plan();
    let targets = plan.probe_targets();
    let probe = FakeRootProbe::new(vec![
        Ok(RootPresence::Absent),
        Err(RootProbeError::new("Not a directory")),
    ]);
    let outcomes = discover_read_only(&targets, &probe);
    assert_eq!(outcomes[0].status, CandidateStatus::Absent);
    assert!(
        matches!(&outcomes[1].status, CandidateStatus::Failed(message) if message.contains("Not a directory"))
    );
    assert_ne!(outcomes[1].status, CandidateStatus::Absent);
}

#[test]
fn failed_configuration_plan_exposes_no_probe_targets_and_empty_plan_is_usable() {
    let failed = plan_from_environment(StartupEnvironment {
        xdg_data_home: None,
        home: None,
    });
    assert!(failed.probe_targets().is_empty());
    let empty = StartupPlan::empty();
    assert!(empty.candidates.is_empty());
    assert!(empty.warnings.is_empty());
    assert!(empty.configuration_failure.is_none());
}
